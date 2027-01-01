//! Keys identifying child widgets and key paths identifying widgets in the persistent tree.

use {
    anyhow::{Context, bail, ensure},
    encoder::Encoder,
    std::{borrow::Cow, fmt, rc::Rc, str::FromStr, sync::Arc},
};

#[cfg(test)]
mod tests;

/// Text form of the path of the root widget.
const ROOT_PATH: &str = "root";
const KEY_MARKER: char = '.';
/// Wraps the text of a key that contains `KEY_MARKER` in the text form of a path.
const KEY_QUOTE: char = '`';
const KEY_QUOTE_ESCAPE: char = '\\';

// Stored representation of a key: a type tag followed by type-specific data.
//
// Comparing the representations of two keys as byte strings gives the order of the keys.
// Tuples and arrays store their items one after another, so no representation
// can be a beginning of another one (otherwise the next item would take part
// in the comparison of unequal items).
//
// - Auto key: `TAG_AUTO` followed by the representation of the position (an integer).
//   It is never an item of a tuple, an array or an option.
// - Integer: a header byte and `n` bytes (`0..=16`), using the smallest possible `n`.
//   Non-negative: the header is `INT_ZERO + n`, followed by the value in big endian.
//   Negative: `n` is chosen for `!value`, the header is `INT_ZERO - 1 - n`,
//   followed by the low `n` bytes of the two's complement value in big endian.
// - Float: 8 bytes, see `encode_float`.
// - Char: its UTF-8 bytes.
// - String: its UTF-8 bytes, escaped and terminated (see `encode_escaped`).
// - Tuple: representations of the items, then `TERMINATOR`.
// - Array: representations of the items, then `TERMINATOR`.
// - Byte array: `TAG_ARRAY`, `TAG_BYTES`, then the bytes, escaped and terminated.
// - Option: `OPTION_NONE`, or `OPTION_SOME` and the representation of the value.

/// Ends strings, tuples and arrays. Less than any tag and any string byte.
const TERMINATOR: u8 = 0x00;
/// Begins the two-byte form of `TERMINATOR` and `ESCAPE` bytes in escaped data.
const ESCAPE: u8 = 0x01;
/// Follows `TAG_ARRAY` in a byte array. Less than any other tag.
const TAG_BYTES: u8 = 0x08;
/// Begins an auto key. Less than the tag of any other key.
const TAG_AUTO: u8 = 0x0C;
const TAG_INT: u8 = 0x10;
const TAG_FLOAT: u8 = 0x20;
const TAG_CHAR: u8 = 0x30;
const TAG_STRING: u8 = 0x40;
const TAG_TUPLE: u8 = 0x50;
const TAG_ARRAY: u8 = 0x60;
const TAG_OPTION: u8 = 0x70;

/// Follows `TAG_OPTION` in `None`.
const OPTION_NONE: u8 = 0x00;
/// Follows `TAG_OPTION` in `Some`. Greater than `OPTION_NONE`.
const OPTION_SOME: u8 = 0x01;

/// Integer header of zero.
const INT_ZERO: u8 = 0x80;
const INT_MAX_LEN: usize = 16;
const FLOAT_SIGN: u64 = 1 << 63;
/// Stored form of NaN. Greater than the stored form of any other float.
const FLOAT_NAN: u64 = u64::MAX;

/// Begins the text form of a byte array.
const BYTES_PREFIX: &str = "0x";
/// Begins the text form of an auto key.
const AUTO_PREFIX: char = '#';
/// Text form of `None`.
const NONE_TEXT: &str = "None";
/// Begins the text form of `Some`.
const SOME_PREFIX: &str = "Some(";
const SOME_SUFFIX: char = ')';

/// Identifies a child among the children of its parent widget.
///
/// A key can be created from a value of any of these types (or a reference to it):
/// - integers;
/// - floats;
/// - `char`;
/// - strings (`&str`, `String`, etc.);
/// - tuples of up to 12 items, all items of supported types;
/// - arrays, slices and `Vec`s of a supported type;
/// - `Option` of a supported type.
///
/// A child that is added to a collection of children without a key
/// (see `Widget::with_key`) gets an *auto key*: the number of the children
/// without a key that were added before it. An auto key cannot be created
/// from a value.
///
/// Keys are ordered by type first: auto keys, then the types in the order
/// of the list above. Then they are ordered by value:
/// - Auto keys are ordered by their number.
/// - Integers are ordered by value. The integer type doesn't matter: `1u8` and `1i64`
///   are the same key.
/// - Floats are ordered by value. The exact float type (`f32` or `f64`)
///   doesn't matter. `-0.0` is the same key as `0.0`.
///   All NaN values are the same key that is greater than any other float.
/// - Tuples are ordered item by item (comparing the items as keys); if all items of
///   the shorter tuple match, the shorter tuple goes first.
/// - Arrays are ordered just like tuples, so arrays with different types of items are
///   ordered by the type of the item first. Arrays of bytes (`u8`) are a special case:
///   they are different from arrays of other integer types and go before them.
///   Empty arrays (except for arrays of bytes) are the same key regardless
///   of the type of the item, and it goes before all other arrays.
/// - Options are ordered like `Option` values: `None` goes first, then `Some` keys
///   ordered by the value inside (compared as a key). `None` is the same key
///   regardless of the type of the value. An option is never the same key as
///   the value inside it or as a tuple: `Some(1)`, `1` and `(1,)` are three keys.
///
/// The text form (`Display` and `FromStr`) looks like the `Debug` output of
/// the original value: `42`, `1.5`, `'a'`, `"some text"`, `(1, "a b")`, `[1, 2]`,
/// `None`, `Some(1)`, with these exceptions:
/// - An auto key is displayed as `#` and its number: `#4`.
/// - Arrays of bytes are displayed in hex: `0x01AB`.
/// - Strings are displayed without quotes if they contain only ASCII letters,
///   digits, `-` and `_` and cannot be confused with a number, an array of bytes
///   or `None`: `title`, `(1, name)`, but `"5"`, `"-5"`, `"inf"`, `"0x01"`, `"None"`.
///
/// Parsing the text form gives the same key, with one exception:
/// a float key created from `f32` may be displayed with fewer digits than
/// its exact value needs, and then it's parsed as a different float.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(Arc<[u8]>);

impl Key {
    /// Stored representation of the key. Comparing the representations
    /// of two keys as byte strings gives the order of the keys.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Creates the auto key of the child that was added without a key
    /// after `position` other children without a key.
    ///
    /// This function is intentionally private. Users are expected to specify keys
    /// that do not clash with auto keys.
    pub(crate) fn auto(position: usize) -> Self {
        let mut out = Encoder(vec![TAG_AUTO]);
        position.encode(&mut out);
        Self(out.0.into())
    }

    /// Whether this is an auto key: the key of a child that was added without a key.
    pub fn is_auto(&self) -> bool {
        self.0.first() == Some(&TAG_AUTO)
    }
}

impl<T: ToKey> From<T> for Key {
    fn from(value: T) -> Self {
        let mut out = Encoder(Vec::new());
        value.encode(&mut out);
        Self(out.0.into())
    }
}

impl From<&Key> for Key {
    fn from(key: &Key) -> Self {
        key.clone()
    }
}

/// Shows the stored bytes and the text form: `Key(0x10812A, 42)`.
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(")?;
        fmt_hex(&self.0, f)?;
        write!(f, ", {self})")
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_key(&mut &*self.0, f)
    }
}

impl FromStr for Key {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        // An auto key cannot be an item of another key, so it's not known to the parser.
        if let Some(position) = text.strip_prefix(AUTO_PREFIX) {
            ensure!(
                !position.is_empty() && position.bytes().all(|byte| byte.is_ascii_digit()),
                "invalid key {text:?}: expected a number after {AUTO_PREFIX:?}"
            );
            let position = position
                .parse()
                .with_context(|| format!("invalid key {text:?}"))?;
            return Ok(Self::auto(position));
        }
        let mut parser = Parser { rest: text };
        let mut out = Encoder(Vec::new());
        parser
            .key(&mut out)
            .and_then(|()| {
                ensure!(
                    parser.rest.is_empty(),
                    "unexpected text {:?} after the key",
                    parser.rest
                );
                Ok(())
            })
            .with_context(|| format!("invalid key {text:?}"))?;
        Ok(Self(out.0.into()))
    }
}

/// Types that can be converted to a `Key`.
///
/// This trait cannot be implemented for other types.
pub trait ToKey {
    #[doc(hidden)]
    fn encode(&self, out: &mut Encoder);

    /// Encodes an array with these items.
    #[doc(hidden)]
    fn encode_array(items: &[Self], out: &mut Encoder)
    where
        Self: Sized,
    {
        out.0.push(TAG_ARRAY);
        for item in items {
            item.encode(out);
        }
        out.0.push(TERMINATOR);
    }
}

mod encoder {
    /// Stored representation of a key that is being created.
    ///
    /// This type cannot be named outside of the parent module,
    /// so `ToKey` cannot be implemented there.
    pub struct Encoder(pub(super) Vec<u8>);
}

fn encode_unsigned(value: u128, out: &mut Encoder) {
    let len = INT_MAX_LEN - value.leading_zeros() as usize / 8;
    out.0.push(TAG_INT);
    out.0.push(INT_ZERO + len as u8);
    out.0
        .extend_from_slice(&value.to_be_bytes()[INT_MAX_LEN - len..]);
}

fn encode_signed(value: i128, out: &mut Encoder) {
    if value >= 0 {
        return encode_unsigned(value as u128, out);
    }
    let len = INT_MAX_LEN - (!value).leading_zeros() as usize / 8;
    out.0.push(TAG_INT);
    out.0.push(INT_ZERO - 1 - len as u8);
    out.0
        .extend_from_slice(&value.to_be_bytes()[INT_MAX_LEN - len..]);
}

/// Stores the bits of the value so that they are ordered like the values:
/// with the sign bit set for positive values and with all bits inverted for negative ones.
fn encode_float(value: f64, out: &mut Encoder) {
    let stored = if value.is_nan() {
        FLOAT_NAN
    } else if value == 0.0 {
        // Positive and negative zero are the same key.
        FLOAT_SIGN
    } else if value.is_sign_negative() {
        !value.to_bits()
    } else {
        value.to_bits() | FLOAT_SIGN
    };
    out.0.push(TAG_FLOAT);
    out.0.extend_from_slice(&stored.to_be_bytes());
}

/// Stores the bytes followed by `TERMINATOR`. `TERMINATOR` and `ESCAPE` bytes are replaced
/// with two bytes: `ESCAPE` and the byte plus one. This keeps the order
/// and ensures that the output is not a beginning of the output for other bytes.
fn encode_escaped(bytes: &[u8], out: &mut Encoder) {
    for &byte in bytes {
        if byte <= ESCAPE {
            out.0.push(ESCAPE);
            out.0.push(byte + 1);
        } else {
            out.0.push(byte);
        }
    }
    out.0.push(TERMINATOR);
}

fn encode_str(text: &str, out: &mut Encoder) {
    out.0.push(TAG_STRING);
    encode_escaped(text.as_bytes(), out);
}

fn encode_bytes(bytes: &[u8], out: &mut Encoder) {
    out.0.push(TAG_ARRAY);
    out.0.push(TAG_BYTES);
    encode_escaped(bytes, out);
}

macro_rules! impl_to_key_for_int {
    ($encode:ident as $wide:ty: $($ty:ty)*) => {
        $(
            impl ToKey for $ty {
                fn encode(&self, out: &mut Encoder) {
                    $encode(*self as $wide, out);
                }
            }
        )*
    };
}

impl_to_key_for_int!(encode_unsigned as u128: u16 u32 u64 u128 usize);
impl_to_key_for_int!(encode_signed as i128: i8 i16 i32 i64 i128 isize);

impl ToKey for u8 {
    fn encode(&self, out: &mut Encoder) {
        encode_unsigned((*self).into(), out);
    }

    fn encode_array(items: &[Self], out: &mut Encoder) {
        encode_bytes(items, out);
    }
}

impl ToKey for f32 {
    fn encode(&self, out: &mut Encoder) {
        encode_float((*self).into(), out);
    }
}

impl ToKey for f64 {
    fn encode(&self, out: &mut Encoder) {
        encode_float(*self, out);
    }
}

impl ToKey for char {
    fn encode(&self, out: &mut Encoder) {
        out.0.push(TAG_CHAR);
        out.0
            .extend_from_slice(self.encode_utf8(&mut [0; 4]).as_bytes());
    }
}

impl ToKey for str {
    fn encode(&self, out: &mut Encoder) {
        encode_str(self, out);
    }
}

impl ToKey for String {
    fn encode(&self, out: &mut Encoder) {
        encode_str(self, out);
    }
}

impl<T: ToKey> ToKey for [T] {
    fn encode(&self, out: &mut Encoder) {
        T::encode_array(self, out);
    }
}

impl<T: ToKey, const N: usize> ToKey for [T; N] {
    fn encode(&self, out: &mut Encoder) {
        T::encode_array(self, out);
    }
}

impl<T: ToKey> ToKey for Vec<T> {
    fn encode(&self, out: &mut Encoder) {
        T::encode_array(self, out);
    }
}

macro_rules! impl_to_key_for_tuple {
    ($($item:ident)*) => {
        impl<$($item: ToKey),*> ToKey for ($($item,)*) {
            #[allow(non_snake_case)]
            fn encode(&self, out: &mut Encoder) {
                let ($($item,)*) = self;
                out.0.push(TAG_TUPLE);
                $($item.encode(out);)*
                out.0.push(TERMINATOR);
            }
        }
    };
}

impl_to_key_for_tuple!();
impl_to_key_for_tuple!(A);
impl_to_key_for_tuple!(A B);
impl_to_key_for_tuple!(A B C);
impl_to_key_for_tuple!(A B C D);
impl_to_key_for_tuple!(A B C D E);
impl_to_key_for_tuple!(A B C D E F);
impl_to_key_for_tuple!(A B C D E F G);
impl_to_key_for_tuple!(A B C D E F G H);
impl_to_key_for_tuple!(A B C D E F G H I);
impl_to_key_for_tuple!(A B C D E F G H I J);
impl_to_key_for_tuple!(A B C D E F G H I J K);
impl_to_key_for_tuple!(A B C D E F G H I J K L);

impl<T: ToKey> ToKey for Option<T> {
    fn encode(&self, out: &mut Encoder) {
        out.0.push(TAG_OPTION);
        match self {
            None => out.0.push(OPTION_NONE),
            Some(value) => {
                out.0.push(OPTION_SOME);
                value.encode(out);
            }
        }
    }
}

macro_rules! impl_to_key_for_pointer {
    ($($ty:ty),*) => {
        $(
            impl<T: ToKey + ?Sized> ToKey for $ty {
                fn encode(&self, out: &mut Encoder) {
                    (**self).encode(out);
                }
            }
        )*
    };
}

impl_to_key_for_pointer!(&T, &mut T, Box<T>, Rc<T>, Arc<T>);

impl<T: ToKey + ToOwned + ?Sized> ToKey for Cow<'_, T> {
    fn encode(&self, out: &mut Encoder) {
        (**self).encode(out);
    }
}

/// Error for a malformed stored representation. Cannot happen for a `Key`.
fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Result<&'a [u8], fmt::Error> {
    let (taken, rest) = bytes.split_at_checked(len).ok_or(fmt::Error)?;
    *bytes = rest;
    Ok(taken)
}

fn take_byte(bytes: &mut &[u8]) -> Result<u8, fmt::Error> {
    Ok(take(bytes, 1)?[0])
}

/// Reverses `encode_escaped`.
fn take_escaped(bytes: &mut &[u8]) -> Result<Vec<u8>, fmt::Error> {
    let mut out = Vec::new();
    loop {
        let byte = take_byte(bytes)?;
        if byte == TERMINATOR {
            return Ok(out);
        }
        if byte == ESCAPE {
            out.push(take_byte(bytes)?.checked_sub(1).ok_or(fmt::Error)?);
        } else {
            out.push(byte);
        }
    }
}

fn fmt_hex(bytes: &[u8], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(BYTES_PREFIX)?;
    for byte in bytes {
        write!(f, "{byte:02X}")?;
    }
    Ok(())
}

/// Writes the items of a tuple or an array. Returns the number of items.
fn fmt_items(bytes: &mut &[u8], f: &mut fmt::Formatter<'_>) -> Result<usize, fmt::Error> {
    let mut count = 0;
    while bytes.first() != Some(&TERMINATOR) {
        if count > 0 {
            f.write_str(", ")?;
        }
        fmt_key(bytes, f)?;
        count += 1;
    }
    take_byte(bytes)?;
    Ok(count)
}

/// Writes the text form of the key at the beginning of `bytes` and removes it from `bytes`.
fn fmt_key(bytes: &mut &[u8], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match take_byte(bytes)? {
        TAG_AUTO => {
            write!(f, "{AUTO_PREFIX}")?;
            fmt_key(bytes, f)
        }
        TAG_INT => {
            let header = take_byte(bytes)?;
            if header >= INT_ZERO {
                let data = take(bytes, usize::from(header - INT_ZERO))?;
                let mut buffer = [0; INT_MAX_LEN];
                let offset = INT_MAX_LEN.checked_sub(data.len()).ok_or(fmt::Error)?;
                buffer[offset..].copy_from_slice(data);
                write!(f, "{}", u128::from_be_bytes(buffer))
            } else {
                let data = take(bytes, usize::from(INT_ZERO - 1 - header))?;
                let mut buffer = [0xFF; INT_MAX_LEN];
                let offset = INT_MAX_LEN.checked_sub(data.len()).ok_or(fmt::Error)?;
                buffer[offset..].copy_from_slice(data);
                write!(f, "{}", i128::from_be_bytes(buffer))
            }
        }
        TAG_FLOAT => {
            let stored = u64::from_be_bytes(take(bytes, 8)?.try_into().map_err(|_| fmt::Error)?);
            let value = if stored == FLOAT_NAN {
                f64::NAN
            } else if stored & FLOAT_SIGN != 0 {
                f64::from_bits(stored & !FLOAT_SIGN)
            } else {
                f64::from_bits(!stored)
            };
            // Show values that came from `f32` the way `f32` shows them.
            let narrow = value as f32;
            if f64::from(narrow) == value {
                write!(f, "{narrow:?}")
            } else {
                write!(f, "{value:?}")
            }
        }
        TAG_CHAR => {
            let len = match bytes.first().ok_or(fmt::Error)? {
                0x00..0x80 => 1,
                0x80..0xE0 => 2,
                0xE0..0xF0 => 3,
                0xF0.. => 4,
            };
            let text = str::from_utf8(take(bytes, len)?).map_err(|_| fmt::Error)?;
            write!(f, "{:?}", text.chars().next().ok_or(fmt::Error)?)
        }
        TAG_STRING => {
            let data = take_escaped(bytes)?;
            let text = str::from_utf8(&data).map_err(|_| fmt::Error)?;
            if is_plain_string(text) {
                f.write_str(text)
            } else {
                write!(f, "{text:?}")
            }
        }
        TAG_TUPLE => {
            f.write_str("(")?;
            if fmt_items(bytes, f)? == 1 {
                f.write_str(",")?;
            }
            f.write_str(")")
        }
        TAG_ARRAY => {
            if bytes.first() == Some(&TAG_BYTES) {
                take_byte(bytes)?;
                fmt_hex(&take_escaped(bytes)?, f)
            } else {
                f.write_str("[")?;
                fmt_items(bytes, f)?;
                f.write_str("]")
            }
        }
        TAG_OPTION => match take_byte(bytes)? {
            OPTION_NONE => f.write_str(NONE_TEXT),
            OPTION_SOME => {
                f.write_str(SOME_PREFIX)?;
                fmt_key(bytes, f)?;
                write!(f, "{SOME_SUFFIX}")
            }
            _ => Err(fmt::Error),
        },
        _ => Err(fmt::Error),
    }
}

/// Whether the text form of a string key is the string itself, without quotes:
/// the string is not empty, contains only ASCII letters, digits, `-` and `_`,
/// and is not the text form of a number, a byte array or `None`.
fn is_plain_string(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        && !text.starts_with(BYTES_PREFIX)
        && text != NONE_TEXT
        && text.parse::<f64>().is_err()
}

/// Parser of the text form of a key.
struct Parser<'a> {
    rest: &'a str,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn next(&mut self) -> anyhow::Result<char> {
        let mut chars = self.rest.chars();
        let char = chars.next().context("unexpected end")?;
        self.rest = chars.as_str();
        Ok(char)
    }

    fn skip_spaces(&mut self) {
        self.rest = self.rest.trim_start_matches(' ');
    }

    fn key(&mut self, out: &mut Encoder) -> anyhow::Result<()> {
        // A string without quotes cannot contain `(`, so this can only be an option.
        if let Some(rest) = self.rest.strip_prefix(SOME_PREFIX) {
            self.rest = rest;
            out.0.push(TAG_OPTION);
            out.0.push(OPTION_SOME);
            self.skip_spaces();
            self.key(out)?;
            self.skip_spaces();
            let char = self.next()?;
            ensure!(
                char == SOME_SUFFIX,
                "expected {SOME_SUFFIX:?}, got {char:?}"
            );
            return Ok(());
        }
        match self.peek().context("unexpected end")? {
            '"' => self.quoted('"')?.encode(out),
            '\'' => {
                let text = self.quoted('\'')?;
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(char), None) => char.encode(out),
                    _ => bail!("expected a single char in '{text}'"),
                }
            }
            '(' => {
                out.0.push(TAG_TUPLE);
                self.items(')', out)?;
                out.0.push(TERMINATOR);
            }
            '[' => {
                out.0.push(TAG_ARRAY);
                let start = out.0.len();
                let item_starts = self.items(']', out)?;
                for item_start in item_starts {
                    ensure!(
                        out.0[item_start] == out.0[start],
                        "array items must have the same type"
                    );
                }
                out.0.push(TERMINATOR);
            }
            _ => self.unquoted(out)?,
        }
        Ok(())
    }

    /// Parses the items of a tuple or an array, including the brackets.
    /// Returns the positions of the items in `out`.
    fn items(&mut self, close: char, out: &mut Encoder) -> anyhow::Result<Vec<usize>> {
        self.next()?;
        let mut starts = Vec::new();
        loop {
            self.skip_spaces();
            if self.peek() == Some(close) {
                self.next()?;
                return Ok(starts);
            }
            starts.push(out.0.len());
            self.key(out)?;
            self.skip_spaces();
            let char = self.next()?;
            if char == close {
                return Ok(starts);
            }
            ensure!(char == ',', "expected ',' or {close:?}, got {char:?}");
        }
    }

    /// Parses a char or a string in the `Debug` format, including the quotes.
    fn quoted(&mut self, quote: char) -> anyhow::Result<String> {
        self.next()?;
        let mut out = String::new();
        loop {
            let char = self.next()?;
            if char == quote {
                return Ok(out);
            }
            if char != '\\' {
                out.push(char);
                continue;
            }
            let escaped = self.next()?;
            out.push(match escaped {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '0' => '\0',
                '\\' | '\'' | '"' => escaped,
                'u' => {
                    let (code, rest) = self
                        .rest
                        .strip_prefix('{')
                        .and_then(|rest| rest.split_once('}'))
                        .context("invalid unicode escape")?;
                    self.rest = rest;
                    u32::from_str_radix(code, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .with_context(|| format!("invalid unicode escape {code:?}"))?
                }
                _ => bail!("unknown escape {escaped:?}"),
            });
        }
    }

    /// Parses an integer, a float, a byte array, `None` or a string without quotes.
    fn unquoted(&mut self, out: &mut Encoder) -> anyhow::Result<()> {
        let end = self
            .rest
            .find([',', ')', ']', ' '])
            .unwrap_or(self.rest.len());
        let (token, rest) = self.rest.split_at(end);
        self.rest = rest;
        if let Some(hex) = token.strip_prefix(BYTES_PREFIX) {
            ensure!(
                hex.len() % 2 == 0 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "invalid byte array {token:?}"
            );
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|index| u8::from_str_radix(&hex[index..index + 2], 16))
                .collect::<Result<Vec<_>, _>>()?;
            bytes.encode(out);
        } else if token == NONE_TEXT {
            None::<()>.encode(out);
        } else if let Ok(value) = token.parse::<u128>() {
            value.encode(out);
        } else if let Ok(value) = token.parse::<i128>() {
            value.encode(out);
        } else if let Ok(value) = token.parse::<f64>() {
            value.encode(out);
        } else if is_plain_string(token) {
            token.encode(out);
        } else {
            bail!("unknown value {token:?}");
        }
        Ok(())
    }
}

/// Path of a widget in the persistent tree, starting from the root widget:
/// the keys of the widgets on the way from the root widget to that widget.
///
/// Intended for debugging and tests. The text form is `.<key>` for each key,
/// e.g. `.0.key1.key2`, and `root` for the root widget.
/// A key whose text form contains `.` is wrapped in backticks, and backticks
/// inside it are escaped with a backslash: ``.`1.5`.`"a.b"` ``.
///
/// Paths are ordered key by key, so a widget goes before its descendants
/// and the root widget goes first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyPath(Vec<Key>);

impl KeyPath {
    /// Path of the root widget.
    pub fn root() -> Self {
        Self::default()
    }

    pub fn keys(&self) -> &[Key] {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, key: impl Into<Key>) {
        self.0.push(key.into());
    }

    /// Path of the child with the specified key of the widget at this path.
    pub fn child(mut self, key: impl Into<Key>) -> Self {
        self.push(key);
        self
    }
}

impl From<Vec<Key>> for KeyPath {
    fn from(keys: Vec<Key>) -> Self {
        Self(keys)
    }
}

impl FromIterator<Key> for KeyPath {
    fn from_iter<I: IntoIterator<Item = Key>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str(ROOT_PATH);
        }
        for key in &self.0 {
            let text = key.to_string();
            if text.contains(KEY_MARKER) {
                let escaped = text.replace(KEY_QUOTE, &format!("{KEY_QUOTE_ESCAPE}{KEY_QUOTE}"));
                write!(f, "{KEY_MARKER}{KEY_QUOTE}{escaped}{KEY_QUOTE}")?;
            } else {
                write!(f, "{KEY_MARKER}{text}")?;
            }
        }
        Ok(())
    }
}

/// Splits the text of the first key off the text of a path without the leading `KEY_MARKER`.
/// Returns the text of the key and the rest of the path.
fn split_key_text(text: &str) -> anyhow::Result<(Cow<'_, str>, &str)> {
    let Some(quoted) = text.strip_prefix(KEY_QUOTE) else {
        let (key, rest) = text.split_at(text.find(KEY_MARKER).unwrap_or(text.len()));
        return Ok((key.into(), rest));
    };
    let mut key = String::new();
    let mut chars = quoted.chars();
    loop {
        let char = chars
            .next()
            .with_context(|| format!("missing closing {KEY_QUOTE:?}"))?;
        if char == KEY_QUOTE {
            return Ok((key.into(), chars.as_str()));
        }
        if char == KEY_QUOTE_ESCAPE && chars.as_str().starts_with(KEY_QUOTE) {
            chars.next();
            key.push(KEY_QUOTE);
        } else {
            key.push(char);
        }
    }
}

impl FromStr for KeyPath {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == ROOT_PATH {
            return Ok(Self::root());
        }
        if !text.starts_with(KEY_MARKER) {
            bail!("invalid key path {text:?}: must be {ROOT_PATH:?} or start with {KEY_MARKER:?}");
        }
        let mut keys = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let Some(after_marker) = rest.strip_prefix(KEY_MARKER) else {
                bail!("invalid key path {text:?}: expected {KEY_MARKER:?} before {rest:?}");
            };
            let (key, after_key) = split_key_text(after_marker)
                .with_context(|| format!("invalid key path {text:?}"))?;
            if key.is_empty() {
                bail!("invalid key path {text:?}: empty key");
            }
            keys.push(
                key.parse()
                    .with_context(|| format!("invalid key path {text:?}"))?,
            );
            rest = after_key;
        }
        Ok(Self(keys))
    }
}
