//! The brand's logo in the title block, in the place of the brand's name. It stands nowhere else:
//! running heads keep the short name.

use std::path::Path;

use cgs::descriptions::FieldAdjustment;
use cgs::door::{Bundle, HeldFile};
use cgs::mark::{self, Fit, Room, Slot, Unit};
use cgs::{Result, below};
use cgs_design::ground_of;
use serde::{Deserialize, Serialize};

use crate::plan::PT_PER_MM;
use crate::style::ResolvedPrintStyle;

/// What the engine leaves between two lines of the title block, in points.
const BLOCK_GAP_PT: f64 = 6.5;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedLogo {
    pub asset_path: String,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Empty space above and below it beyond the block's own gap, for the brand's clear space.
    pub pad_mm: f64,
    /// The brand's name, as the picture's alternative text.
    pub alt: String,
}

/// The logo of an order, written where the engine reads it.
pub struct Logo {
    file: HeldFile,
    asset_path: String,
    alt: String,
}

/// What a design gives: a logo to draw, or why the name is written although there is a file.
pub enum Staged {
    Logo(Logo),
    Name(Option<FieldAdjustment>),
}

/// The brand's wide mark for the ground of the pages, written below `work_dir`.
pub fn stage(design: &Bundle, style: &ResolvedPrintStyle, work_dir: &Path) -> Result<Staged> {
    let ground = ground_of(&style.look.ground);
    let Some(file) = mark::pick(design.files("brand"), Slot::Wide, ground) else {
        return Ok(Staged::Name(None));
    };
    if mark::aspect(file).is_none() {
        let told = mark::no_size(file, "the name as text");
        return Ok(Staged::Name(Some(told)));
    }
    let kind = if file.media_type == "image/png" {
        "png"
    } else {
        "svg"
    };
    let asset_path = format!("assets/brand-logo.{kind}");
    below::ensure_dir(&work_dir.join("assets"))?;
    below::write_file(work_dir, &asset_path, &file.bytes)?;
    let brand = &style.brand;
    let alt = brand.display_name.as_ref().or(brand.short_name.as_ref());
    Ok(Staged::Logo(Logo {
        file: file.clone(),
        asset_path,
        alt: alt.cloned().unwrap_or_else(|| "Logo".to_owned()),
    }))
}

impl Logo {
    /// The mark in a title block `block_mm` wide: two lines of the body text high, at most half the
    /// block wide, by what the brand asks. `None` cannot happen for a file [`stage`] took.
    pub fn planned(
        &self,
        style: &ResolvedPrintStyle,
        block_mm: f64,
        line_mm: f64,
    ) -> Option<PlannedLogo> {
        let Fit {
            width,
            height,
            clear,
            ..
        } = mark::fit(
            &self.file,
            &Room {
                height: 2.0 * line_mm,
                width: block_mm / 2.0,
                min_height: style.mark.min_height,
                clear_space: style.mark.clear_space,
            },
        )?;
        Some(PlannedLogo {
            asset_path: self.asset_path.clone(),
            width_mm: width,
            height_mm: height,
            pad_mm: (clear - BLOCK_GAP_PT / PT_PER_MM).max(0.0),
            alt: self.alt.clone(),
        })
    }
}

impl PlannedLogo {
    /// How much higher the title block is with it. `replaces_line`: the name stood on a line of its
    /// own, which is now free.
    pub fn extra_mm(&self, replaces_line: bool, line_mm: f64) -> f64 {
        let gap = BLOCK_GAP_PT / PT_PER_MM;
        let freed = if replaces_line { line_mm + gap } else { 0.0 };
        self.height_mm + 2.0 * self.pad_mm + gap - freed
    }

    /// Told where the width of the block made it lower than the brand's smallest height.
    pub fn below_min(&self, style: &ResolvedPrintStyle) -> Option<FieldAdjustment> {
        mark::below_min(
            style.mark.min_height,
            self.height_mm,
            Unit::Mm,
            "half the title block",
        )
    }
}
