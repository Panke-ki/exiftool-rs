//! The Clean button: removes the metadata of the current file, once the
//! user has confirmed it.
//!
//! What goes is what ExifTool's `-all=` removes, and the common tags of a
//! TIFF's IFD0, which `-all=` leaves. What the picture needs to look the
//! same is put back: its orientation and its color space.

use eframe::egui::{self, Align, Layout, RichText};
use exiftool_rs::ExifTool;

use crate::App;

/// Copied back from the file: its orientation, and ExifTool's
/// `ColorSpaceTags` shortcut.
const KEPT: &[&str] = &["EXIF:Orientation", "ExifIFD:ColorSpace", "ExifIFD:Gamma", "InteropIFD:InteropIndex", "ICC_Profile"];

/// ExifTool's `CommonIFD0` shortcut, and the other names an IFD0 may hold.
/// `-all=` leaves the IFD0 of a TIFF, which has the picture's structure too.
const TIFF_IFD0: &[&str] = &[
    "ImageDescription", "Make", "Model", "Software", "ModifyDate", "Artist", "Copyright", "Rating", "RatingPercent",
    "DNGLensInfo", "PanasonicTitle", "PanasonicTitle2", "XPTitle", "XPComment", "XPAuthor", "XPKeywords", "XPSubject",
    "HostComputer", "DocumentName", "PageName",
];

/// The RAW types (ExifTool's `FileType`): their maker notes and IFDs are
/// what a converter develops the picture with.
const RAW: &[&str] = &[
    "3FR", "ARQ", "ARW", "CR2", "CR3", "CRW", "CS1", "DCR", "DNG", "EIP", "ERF", "FFF", "GPR", "IIQ", "K25", "KDC", "LRI",
    "MEF", "MOS", "MRW", "NEF", "NRW", "ORF", "ORI", "PEF", "RAF", "RAW", "RW2", "RWL", "RWZ", "SR2", "SRF", "SRW", "STI", "X3F",
];

/// The confirmation, while the window shows it.
#[derive(Default)]
pub struct Confirmation {
    /// The first button has been given the focus
    focused: bool,
    /// What had the focus before
    return_focus: Option<egui::Id>,
}

impl App {
    /// The current file's type, as ExifTool found it in its content.
    fn file_type(&self) -> &str {
        self.tags.iter().find(|t| t.name == "FileType").map_or("", |t| t.print_value.as_str())
    }

    /// The button, in the toolbar.
    pub fn clean_button(&mut self, ui: &mut egui::Ui) {
        let raw = RAW.contains(&self.file_type());
        let button = ui
            .add_enabled(!self.tags.is_empty() && !raw, egui::Button::new(self.text("clean")))
            .on_hover_text(self.text("tooltip_clean"))
            .on_disabled_hover_text(self.text(if raw { "clean_raw" } else { "tooltip_clean" }));
        if button.clicked() {
            self.cleaning = Some(Confirmation::default());
        }
    }

    pub fn clean_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut confirmation) = self.cleaning.take() else {
            return;
        };
        let file = self.files.get(self.current).and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        let focus = ctx.memory(|m| m.focused());
        let (mut clean, mut cancel) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("clean")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(240.0, 460.0));
            ui.label(RichText::new(self.text("clean_title").replace("{file}", &file)).heading());
            ui.add_space(8.0);
            ui.label(self.text("clean_what"));
            ui.add_space(6.0);
            // (the copy to share is not that one)
            ui.label(RichText::new(self.text("clean_original").replace("{original}", &format!("{file}_original"))).strong());
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = ui.button(self.text("clean"));
                clean = button.clicked();
                cancel = ui.button(self.text("cancel")).clicked();
                if !confirmation.focused {
                    confirmation.focused = true;
                    confirmation.return_focus = focus;
                    button.request_focus();
                }
            });
        });
        if !clean && !cancel && !modal.should_close() {
            self.cleaning = Some(confirmation);
            return;
        }
        self.focus_back = confirmation.return_focus;
        if clean {
            self.clean_metadata();
        }
    }

    /// Removes the metadata of the current file, whose original is kept
    /// beside it. The edits not saved stay pending. Returns whether the file
    /// could be written.
    pub fn clean_metadata(&mut self) -> bool {
        let Some(path) = self.files.get(self.current).cloned() else {
            return false;
        };
        let mut et = ExifTool::with_options(Self::options(&self.lang));
        et.set_new_value("all", None);
        if matches!(self.file_type(), "TIFF" | "BTF") {
            for tag in TIFF_IFD0 {
                et.set_new_value(&format!("IFD0:{tag}"), None);
            }
        }
        // (a file with nothing to remove is left alone; one written is a new
        // file, its size or its date another)
        let state = || std::fs::metadata(&path).ok().map(|m| (m.len(), m.modified().ok()));
        let before = state();
        let written = et.set_new_values_from_file(&path, Some(KEPT)).and_then(|_| et.write_info(&path, &path));
        // (not those about what is put back: the profile, deleted then
        // copied, and a file that has none of it)
        let warnings: Vec<String> = et
            .write_warnings()
            .into_iter()
            .filter(|w| !w.starts_with("ICC_Profile deleted") && !w.starts_with("No writable tags set from"))
            .collect();
        match written {
            Ok(_) => {
                let changed = state() != before;
                self.previews.invalidate(&path);
                let pending = std::mem::take(&mut self.pending_edits);
                self.load_current();
                self.pending_edits = pending;
                self.status = self.text(if changed { "cleaned" } else { "clean_nothing" }).replace("{n}", &self.tags.len().to_string());
                if warnings.is_empty() && changed {
                    self.flash_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(1500));
                } else if !warnings.is_empty() {
                    // (what could not be removed, or can be recovered)
                    self.status += &format!(" — {}", warnings.join("; "));
                }
                true
            }
            Err(e) => {
                let reason = if warnings.is_empty() { e.to_string() } else { warnings.join("; ") };
                self.status = format!("{}: {}", self.text("save_error"), reason);
                false
            }
        }
    }
}
