//! Conversion of single `lightningcss` values to [typed values](super::values).

use {
    super::values::{
        Alignment, Background, BorderStyle, EmSuffix, GridAutoFlow, Length, LineHeight,
        LinearGradient, Position, RelativePoint,
    },
    crate::types::LpxSuffix,
    anyhow::{Context, Result, bail},
    lightningcss::{
        properties::{
            align::{AlignSelf, GapValue, SelfPosition},
            background,
            border::{BorderSideWidth, LineStyle},
            font::{self, FontSize, VerticalAlign, VerticalAlignKeyword},
            grid::{self, GridLine},
            position,
            size::Size,
            text::TextAlign,
        },
        values::{
            color::CssColor,
            gradient::{self, Gradient, GradientItem, LineDirection},
            image::Image,
            length::{self, LengthPercentage, LengthPercentageOrAuto, LengthValue},
            percentage::DimensionPercentage,
            position::{HorizontalPositionKeyword, VerticalPositionKeyword},
        },
    },
    tiny_skia::{Color, GradientStop},
};

pub(super) fn color(value: &CssColor) -> Result<Color> {
    if let CssColor::RGBA(color) = value {
        Ok(Color::from_rgba8(
            color.red,
            color.green,
            color.blue,
            color.alpha,
        ))
    } else {
        bail!("unsupported color (use rgb): {value:?}")
    }
}

pub(super) fn length(value: &LengthValue) -> Result<Length> {
    match value {
        LengthValue::Px(value) => Ok(Length::Px((*value).lpx())),
        LengthValue::Em(value) => Ok(Length::Em((*value).em())),
        _ => bail!("unsupported length unit (use px or em): {value:?}"),
    }
}

pub(super) fn length_percentage(value: &LengthPercentage) -> Result<Length> {
    match value {
        DimensionPercentage::Dimension(value) => length(value),
        DimensionPercentage::Percentage(_) => bail!("percentage is not supported here"),
        DimensionPercentage::Calc(_) => bail!("calc is not supported"),
    }
}

/// Returns `None` for `auto`.
pub(super) fn length_percentage_or_auto(value: &LengthPercentageOrAuto) -> Result<Option<Length>> {
    match value {
        LengthPercentageOrAuto::Auto => Ok(None),
        LengthPercentageOrAuto::LengthPercentage(value) => length_percentage(value).map(Some),
    }
}

pub(super) fn padding(value: &LengthPercentageOrAuto) -> Result<Length> {
    length_percentage_or_auto(value)?.context("auto is not supported in padding")
}

/// Returns `None` for `auto`.
pub(super) fn size(value: &Size) -> Result<Option<Length>> {
    match value {
        Size::Auto => Ok(None),
        Size::LengthPercentage(value) => length_percentage(value).map(Some),
        _ => bail!("unsupported size: {value:?}"),
    }
}

pub(super) fn gap(value: &GapValue) -> Result<Length> {
    match value {
        GapValue::Normal => Ok(Length::ZERO),
        GapValue::LengthPercentage(value) => length_percentage(value),
    }
}

pub(super) fn font_size(value: &FontSize) -> Result<Length> {
    // `em` is not supported because in CSS it's relative to the parent's font size,
    // unlike `em` in any other property.
    if let FontSize::Length(DimensionPercentage::Dimension(LengthValue::Px(value))) = value {
        Ok(Length::Px((*value).lpx()))
    } else {
        bail!("unsupported font size (use px): {value:?}")
    }
}

pub(super) fn line_height(value: &font::LineHeight) -> Result<LineHeight> {
    match value {
        font::LineHeight::Normal => Ok(LineHeight::Normal),
        font::LineHeight::Number(value) => Ok(LineHeight::Number(*value)),
        font::LineHeight::Length(value) => match value {
            DimensionPercentage::Dimension(value) => Ok(LineHeight::Length(length(value)?)),
            DimensionPercentage::Percentage(value) => Ok(LineHeight::Number(value.0)),
            DimensionPercentage::Calc(_) => bail!("calc is not supported"),
        },
    }
}

pub(super) fn border_width(value: &BorderSideWidth) -> Result<Length> {
    if let BorderSideWidth::Length(value) = value {
        match value {
            length::Length::Value(value) => length(value),
            length::Length::Calc(_) => bail!("calc is not supported"),
        }
    } else {
        bail!("unsupported border width (use explicit width): {value:?}")
    }
}

pub(super) fn border_style(value: &LineStyle) -> Result<BorderStyle> {
    match value {
        LineStyle::None => Ok(BorderStyle::None),
        LineStyle::Solid => Ok(BorderStyle::Solid),
        _ => bail!("unsupported border style (use solid or none): {value:?}"),
    }
}

fn linear_gradient(value: &gradient::LinearGradient) -> Result<LinearGradient> {
    let (start, end) = match &value.direction {
        LineDirection::Angle(_) => bail!("angle is not supported in gradient"),
        LineDirection::Horizontal(value) => match value {
            HorizontalPositionKeyword::Left => {
                (RelativePoint::new(1.0, 0.0), RelativePoint::new(0.0, 0.0))
            }
            HorizontalPositionKeyword::Right => {
                (RelativePoint::new(0.0, 0.0), RelativePoint::new(1.0, 0.0))
            }
        },
        LineDirection::Vertical(value) => match value {
            VerticalPositionKeyword::Top => {
                (RelativePoint::new(0.0, 1.0), RelativePoint::new(0.0, 0.0))
            }
            VerticalPositionKeyword::Bottom => {
                (RelativePoint::new(0.0, 0.0), RelativePoint::new(0.0, 1.0))
            }
        },
        LineDirection::Corner {
            horizontal,
            vertical,
        } => match (horizontal, vertical) {
            (HorizontalPositionKeyword::Left, VerticalPositionKeyword::Top) => {
                (RelativePoint::new(1.0, 1.0), RelativePoint::new(0.0, 0.0))
            }
            (HorizontalPositionKeyword::Right, VerticalPositionKeyword::Top) => {
                (RelativePoint::new(0.0, 1.0), RelativePoint::new(1.0, 0.0))
            }
            (HorizontalPositionKeyword::Left, VerticalPositionKeyword::Bottom) => {
                (RelativePoint::new(1.0, 0.0), RelativePoint::new(0.0, 1.0))
            }
            (HorizontalPositionKeyword::Right, VerticalPositionKeyword::Bottom) => {
                (RelativePoint::new(0.0, 0.0), RelativePoint::new(1.0, 1.0))
            }
        },
    };
    let mut stops = Vec::new();
    for item in &value.items {
        match item {
            GradientItem::ColorStop(stop) => {
                let position = stop
                    .position
                    .as_ref()
                    .context("gradient stop without position is not supported")?;
                let position = match position {
                    DimensionPercentage::Dimension(_) => {
                        bail!("absolute position in gradient is not supported")
                    }
                    DimensionPercentage::Percentage(value) => value.0,
                    DimensionPercentage::Calc(_) => bail!("calc is not supported"),
                };
                stops.push(GradientStop::new(position, color(&stop.color)?));
            }
            GradientItem::Hint(_) => bail!("gradient hints are not supported"),
        }
    }
    Ok(LinearGradient { start, end, stops })
}

pub(super) fn background(value: &background::Background<'_>) -> Result<Background> {
    match &value.image {
        Image::None => Ok(Background::Color(color(&value.color)?)),
        Image::Gradient(gradient) => match gradient.as_ref() {
            Gradient::Linear(gradient) => {
                Ok(Background::LinearGradient(linear_gradient(gradient)?))
            }
            _ => bail!("unsupported gradient (use linear-gradient)"),
        },
        Image::Url(_) => bail!("url() is not supported in background"),
        Image::ImageSet(_) => bail!("image-set() is not supported in background"),
    }
}

pub(super) fn text_align(value: &TextAlign) -> Result<Alignment> {
    match value {
        TextAlign::Start => Ok(Alignment::Start),
        TextAlign::Center => Ok(Alignment::Middle),
        TextAlign::End => Ok(Alignment::End),
        _ => bail!("unsupported text-align (use start, center or end): {value:?}"),
    }
}

/// Returns `None` for `auto`.
pub(super) fn align_self(value: &AlignSelf) -> Result<Option<Alignment>> {
    match value {
        AlignSelf::Auto => Ok(None),
        AlignSelf::SelfPosition {
            overflow: None,
            value,
        } => match value {
            SelfPosition::Start => Ok(Some(Alignment::Start)),
            SelfPosition::Center => Ok(Some(Alignment::Middle)),
            SelfPosition::End => Ok(Some(Alignment::End)),
            _ => bail!("unsupported align-self (use start, center or end)"),
        },
        _ => bail!("unsupported align-self (use start, center or end)"),
    }
}

pub(super) fn vertical_align(value: &VerticalAlign) -> Result<Alignment> {
    match value {
        VerticalAlign::Keyword(VerticalAlignKeyword::Top) => Ok(Alignment::Start),
        VerticalAlign::Keyword(VerticalAlignKeyword::Middle) => Ok(Alignment::Middle),
        VerticalAlign::Keyword(VerticalAlignKeyword::Bottom) => Ok(Alignment::End),
        _ => bail!("unsupported vertical-align (use top, middle or bottom): {value:?}"),
    }
}

pub(super) fn position(value: &position::Position) -> Result<Position> {
    match value {
        position::Position::Static => Ok(Position::Static),
        position::Position::Absolute => Ok(Position::Absolute),
        _ => bail!("unsupported position (use static or absolute): {value:?}"),
    }
}

pub(super) fn grid_auto_flow(value: &grid::GridAutoFlow) -> Result<GridAutoFlow> {
    if *value == grid::GridAutoFlow::Row {
        Ok(GridAutoFlow::Row)
    } else if *value == grid::GridAutoFlow::Column {
        Ok(GridAutoFlow::Column)
    } else {
        bail!("unsupported grid-auto-flow (use row or column): {value:?}")
    }
}

/// Returns `None` for `auto`.
pub(super) fn grid_line(value: &GridLine<'_>) -> Result<Option<i32>> {
    match value {
        GridLine::Auto => Ok(None),
        GridLine::Line { index, name } => {
            if name.is_some() {
                bail!("named grid lines are not supported");
            }
            Ok(Some(*index))
        }
        GridLine::Area { .. } | GridLine::Span { .. } => {
            bail!("unsupported grid line (use a number): {value:?}")
        }
    }
}
