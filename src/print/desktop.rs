use super::{Line, PAGE_HEIGHT, PAGE_WIDTH, Sheet, paginate};
use krilla::Document;
use krilla::geom::Point;
use krilla::page::PageSettings;
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use parley::{
    FontContext, FontFamily, FontWeight, Layout, LayoutContext, PositionedLayoutItem, StyleProperty,
};
use std::path::Path;

struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<()>,
}

impl Typesetter {
    fn layout(&mut self, text: &str, size: f32, bold: bool, width: f32) -> Layout<()> {
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, false);
        builder.push_default(FontFamily::from("sans-serif"));
        builder.push_default(StyleProperty::FontSize(size));
        if bold {
            builder.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(Some(width));
        layout
    }

    fn height(&mut self, line: &Line) -> f32 {
        line.cells
            .iter()
            .map(|c| self.layout(&c.text, line.size, line.bold, c.width).height())
            .fold(line.size, f32::max)
    }
}

fn draw(surface: &mut Surface, layout: &Layout<()>, text: &str, x: f32, y: f32) {
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let run = glyph_run.run();
            let size = run.font_size();
            let data = run.font();
            let variations: Vec<(Tag, f32)> = run
                .synthesis()
                .variation_settings()
                .map(|(tag, value)| (Tag::new(&tag.to_bytes()), value))
                .collect();
            let bytes: Vec<u8> = data.data.data().to_vec();
            let Some(font) = Font::new_variable(bytes.into(), data.index, &variations) else {
                continue;
            };
            let glyphs: Vec<KrillaGlyph> = run
                .visual_clusters()
                .flat_map(|cluster| {
                    let range = cluster.text_range();
                    cluster.glyphs().map(move |g| KrillaGlyph {
                        glyph_id: GlyphId::new(g.id),
                        text_range: range.clone(),
                        x_advance: g.advance / size,
                        x_offset: g.x / size,
                        y_offset: -g.y / size,
                        y_advance: 0.0,
                        location: None,
                    })
                })
                .collect();
            surface.draw_glyphs(
                Point::from_xy(x + glyph_run.offset(), y + glyph_run.baseline()),
                &glyphs,
                font,
                text,
                size,
                false,
            );
        }
    }
}

fn pdf(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let mut typesetter = Typesetter {
        fonts: FontContext::new(),
        layouts: LayoutContext::new(),
    };
    let settings = PageSettings::from_wh(PAGE_WIDTH, PAGE_HEIGHT).ok_or("PDF")?;
    let mut document = Document::new();
    for lines in paginate(sheet, |line| typesetter.height(line)) {
        let mut page = document.start_page_with(settings.clone());
        let mut surface = page.surface();
        for (top, line) in lines {
            for cell in &line.cells {
                let layout = typesetter.layout(&cell.text, line.size, line.bold, cell.width);
                draw(&mut surface, &layout, &cell.text, cell.x, top);
            }
        }
        surface.finish();
        page.finish();
    }
    document.finish().map_err(|e| format!("PDF: {e:?}"))
}

/// Opens the file with the default PDF viewer, where it is printed from.
fn open(path: &Path) -> Result<(), String> {
    let mut command = if cfg!(target_os = "windows") {
        let mut command = std::process::Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    let mut child = command.arg(path).spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn print(sheet: &Sheet) -> Result<(), String> {
    let dir = crate::storage::app_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("oxyshop-print.pdf");
    std::fs::write(&path, pdf(sheet)?).map_err(|e| e.to_string())?;
    if cfg!(test) {
        return Ok(());
    }
    open(&path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::Section;

    #[test]
    fn a_pdf_is_produced_for_several_scripts() -> Result<(), String> {
        let names = ["Crème fraîche", "Молоко", "牛奶", "दूध", "நீர்", "นม", "ወተት"];
        let sheet = Sheet {
            title: "Stock".into(),
            headers: ["Name", "Qty", "Target", "Date"].map(String::from),
            sections: vec![Section {
                title: "Food".into(),
                rows: names
                    .map(|n| [n.to_string(), "1".into(), "2".into(), String::new()])
                    .to_vec(),
            }],
        };
        let bytes = pdf(&sheet)?;
        assert!(bytes.starts_with(b"%PDF"));
        if let Ok(path) = std::env::var("OXYSHOP_PDF_SAMPLE") {
            std::fs::write(path, bytes).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
