#!/bin/bash

# Build and run tests in a docker container.
# Arguments are passed to the test runner.
#
# Variables:
# BUILD_MODE ("debug" or "release", default = "debug")
# CAPTURE_FULL_SCREEN (optional): if set, it's passed to the tests, which save
#     an image of the whole screen when a snapshot cannot be taken as expected.
# DOCKER_SHARE (optional): if set, this directory is mounted as /app
#     instead of the repo directory. Repo files are copied to it
#     (excluding "target") before each build in docker. When the script
#     exits, "tests/snapshots" is copied back to the repo, so new snapshots
#     appear in it whether the tests succeed or fail.

set -ex -o pipefail

cd "$(dirname "$0")/../.."

if [[ $BUILD_MODE == "release" ]]; then
    CARGO_ARGS="--release"
else
    BUILD_MODE="debug"
    CARGO_ARGS=""
fi

# Host directory that is mounted as /app in containers.
APP_DIR="${DOCKER_SHARE:-$PWD}"

# Check if widgem_xfce container is running.
if [[ -z $(docker ps -q -f name=widgem_xfce) ]]; then
    ./tests/scripts/setup_docker.sh
fi

ENVS=
if [[ -n $NO_COLOR ]]; then
    ENVS=$(echo $ENVS --env "NO_COLOR=$NO_COLOR")
fi
if [[ -n $CARGO_TERM_COLOR ]]; then
    ENVS=$(echo $ENVS --env "CARGO_TERM_COLOR=$CARGO_TERM_COLOR")
fi
if [[ -n $CAPTURE_FULL_SCREEN ]]; then
    ENVS=$(echo $ENVS --env "CAPTURE_FULL_SCREEN=$CAPTURE_FULL_SCREEN")
fi

RSYNC="rsync"
if [[ $OSTYPE == darwin* ]]; then
    # Homebrew's rsync (3.4+) opens every parent directory of
    # the destination, which fails in a sandbox that doesn't allow
    # reading parent directories. System rsync (openrsync) doesn't do that.
    # It spawns "rsync" from PATH as the receiver, so set it explicitly.
    RSYNC="/usr/bin/rsync --rsync-path=/usr/bin/rsync"
fi

# Copies the snapshots that the tests have written to the shared directory
# back to the repo. Files of the repo are not deleted.
copy_snapshots_to_repo() {
    if [[ -d $DOCKER_SHARE/tests/snapshots ]]; then
        $RSYNC --archive "$DOCKER_SHARE/tests/snapshots/" "$PWD/tests/snapshots/"
    fi
}

if [[ -z $CI ]]; then
    # Host OS may not be compatible with Docker environment,
    # so we build test binary using widgem_builder Docker image.

    # Check if widgem_builder image exists.
    if [[ -z $(docker images -q widgem_builder 2> /dev/null) ]]; then
        ./tests/scripts/setup_docker.sh
    fi

    if [[ -n $DOCKER_SHARE ]]; then
        # Copy repo files to the shared directory. Excluded "target" is not
        # deleted on the receiving side, so the build cache is preserved.
        mkdir -p "$DOCKER_SHARE"
        $RSYNC --archive --delete --exclude /target "$PWD/" "$DOCKER_SHARE/"
        # The trap keeps the exit status of the script.
        trap copy_snapshots_to_repo EXIT
    fi

    # Build test binary in docker.
    # Rustup is installed without a toolchain. The toolchain specified in
    # rust-toolchain.toml is installed automatically on the first cargo run.
    docker run $ENVS \
        --mount "type=bind,src=$APP_DIR,dst=/app" \
        widgem_builder \
        "command -v rustup || \
            curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | \
            sh -s -- --default-toolchain none -y
        cargo build --package widgem_tests --locked $CARGO_ARGS"

    BIN_DIR="/app/target/docker/target/$BUILD_MODE"
else
    # CI uses the same OS as widgem_xfce image, so we can build test binary
    # directly on the current system.
    cargo build --package widgem_tests --locked $CARGO_ARGS

    BIN_DIR="/app/target/$BUILD_MODE"
fi


# Run test binaries in the widgem_xfce container.
DOCKER_TEST_CMD=$(echo \
    docker exec $ENVS \
        widgem_xfce "$BIN_DIR/widgem_tests"
)
if [[ $# -gt 0 ]]; then
    $DOCKER_TEST_CMD $*
else
    $DOCKER_TEST_CMD test

    # Run extra tests (Docker only)

    RESULT="$(docker exec widgem_xfce "$BIN_DIR/work_area")"
    EXPECTED="[(0, 27, 1600, 873)]"
    { set +x; } 2>/dev/null
    if [ "$RESULT" != "$EXPECTED" ]; then
        echo "Expected '$EXPECTED', got '$RESULT'"
        exit 1
    fi
    set -x

    test_work_area() {
        CONFIG="$1"
        EXPECTED="$2"
        RESULT="$(
            docker run --rm \
                --name widgem_xfce2 \
                --mount "type=bind,source=$APP_DIR,target=/app" \
                --mount "type=bind,source=$APP_DIR/tests/xfce/xfce4-panel-$CONFIG.xml,target=/root/.config/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml" \
                --publish 25902:5901 \
                widgem_xfce \
                "$BIN_DIR/work_area" \
            | tail -1
        )"
        { set +x; } 2>/dev/null
        if [ "$RESULT" != "$EXPECTED" ]; then
            echo "Expected '$EXPECTED', got '$RESULT'"
            exit 1
        fi
        set -x
    }

    test_work_area top50 "[(0, 51, 1600, 849)]"
    # 900 - 51 - 26 = 823
    test_work_area top50-bottom25 "[(0, 51, 1600, 823)]"

    test_work_area left26-bottom48 "[(27, 0, 1573, 851)]"
    test_work_area right26-bottom48 "[(0, 0, 1573, 851)]"
    test_work_area middle-vertical-bottom48 "[(0, 0, 1600, 851)]"

    { set +x; } 2>/dev/null
    echo "extra tests succeeded"
    set -x
fi
