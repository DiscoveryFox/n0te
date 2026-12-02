//! LaTeX formulas without a TeX installation (the iPad, feature "typst-math"; see `latex`):
//! MiTeX turns the LaTeX math into Typst math, Typst sets it (New Computer Modern Math, from
//! typst-assets) and typst-svg writes it as an SVG whose glyphs are outlines, so iced's SVG
//! renderer needs no fonts for it. MiTeX's Typst definitions (the commands its output calls)
//! are vendored in `typst/mitex` (MiTeX 0.2.4, Apache-2.0; xarrow replaced, see there).
//!
//! The fonts, the library and MiTeX's definitions are made once; each formula is a small main
//! file evaluated against them. Typst caches what it computed between compiles (comemo); the
//! cache is trimmed after every formula.

use std::sync::LazyLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

/// MiTeX's Typst definitions, at the paths its files import each other by.
const SPECS: &[(&str, &str)] = &[
    ("/mitex/specs/mod.typ", include_str!("../typst/mitex/specs/mod.typ")),
    ("/mitex/specs/prelude.typ", include_str!("../typst/mitex/specs/prelude.typ")),
    ("/mitex/specs/latex/standard.typ", include_str!("../typst/mitex/specs/latex/standard.typ")),
];

fn file_id(path: &str) -> FileId {
    FileId::new(RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).expect("a valid virtual path")))
}

/// What every formula shares.
struct Base {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    specs: Vec<Source>,
}

static BASE: LazyLock<Base> = LazyLock::new(|| {
    let fonts: Vec<Font> = typst_assets::fonts().flat_map(|data| Font::iter(Bytes::new(data))).collect();
    Base {
        library: LazyHash::new(<Library as LibraryExt>::default()),
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        fonts,
        specs: SPECS.iter().map(|(path, text)| Source::new(file_id(path), (*text).to_string())).collect(),
    }
});

/// One formula's world: the shared base and its main file.
struct MathWorld {
    main: Source,
}

impl World for MathWorld {
    fn library(&self) -> &LazyHash<Library> {
        &BASE.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &BASE.book
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            return Ok(self.main.clone());
        }
        BASE.specs.iter().find(|s| s.id() == id).cloned().ok_or_else(|| FileError::NotFound(id.vpath().get_without_slash().into()))
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        // Formulas read no files (images, data): only MiTeX's sources exist.
        Err(FileError::NotFound(id.vpath().get_without_slash().into()))
    }
    fn font(&self, index: usize) -> Option<Font> {
        BASE.fonts.get(index).cloned()
    }
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// A formula as SVG and its size in points (10 pt text, as TeX's).
pub struct Svg {
    pub svg: String,
    pub width_pt: f32,
    pub height_pt: f32,
}

/// `text` as a Typst string literal.
fn literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The Typst file that sets the converted formula `math` (display style: `$$…$$`).
fn main_file(math: &str, display: bool) -> String {
    format!(
        "#import \"/mitex/specs/mod.typ\": mitex-scope\n\
         #set page(width: auto, height: auto, margin: 1pt, fill: none)\n\
         #set text(size: 10pt, font: \"New Computer Modern\", top-edge: \"bounds\", bottom-edge: \"bounds\")\n\
         #math.equation(block: {display}, eval(\"$\" + {lit} + \"$\", scope: mitex-scope))\n",
        lit = literal(math)
    )
}

/// The LaTeX math `latex` as an SVG (display style: `$$…$$`), or what went wrong in words.
pub fn render(latex: &str, display: bool) -> Result<Svg, String> {
    let math = mitex::convert_math(latex, None)?;
    let world = MathWorld { main: Source::new(file_id("/main.typ"), main_file(&math, display)) };
    let result = typst::compile::<PagedDocument>(&world).output;
    typst::comemo::evict(20);
    let doc = result.map_err(|errors| errors.first().map(|e| e.message.to_string()).unwrap_or_else(|| "Typst".to_string()))?;
    let page = doc.pages().first().ok_or("leer")?;
    let size = page.frame.size();
    let svg = typst_svg::svg(page, &typst_svg::SvgOptions::default());
    Ok(Svg { svg, width_pt: size.x.to_pt() as f32, height_pt: size.y.to_pt() as f32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_become_svgs_without_tex() {
        for (latex, display) in [
            (r"\int_0^1 x^2\,dx = \frac{1}{3}", true),
            (r"\sum_{k=1}^{n} k = \frac{n(n+1)}{2}", true),
            (r"f(x) = \sqrt{x^2+1} \cdot \sin\alpha", false),
            (r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}", true),
            (r"\lim_{x\to\infty} \left(1+\frac1x\right)^x = e", true),
            (r"\mathbb{R}\setminus\{0\}", false),
            (r"a \xrightarrow{f} b", false),
            (r"\text{Fläche } A = \pi r^2", false),
        ] {
            let s = render(latex, display).unwrap_or_else(|e| panic!("{latex}: {e}"));
            // N0TE_TYPST_DUMP=<dir>: the SVGs to look at.
            if let Some(dir) = std::env::var_os("N0TE_TYPST_DUMP") {
                let name: String = latex.chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect();
                let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{name}.svg")), &s.svg);
            }
            assert!(s.svg.starts_with("<svg") && s.svg.contains("<path"), "{latex}: glyphs as outlines");
            assert!(s.width_pt > 5.0 && s.height_pt > 4.0 && s.width_pt < 400.0, "{latex}: {}×{}", s.width_pt, s.height_pt);
        }
        let tall = render(r"\frac{1}{2}", true).unwrap();
        let flat = render(r"x", false).unwrap();
        assert!(tall.height_pt > flat.height_pt, "a fraction is taller than a letter");
        assert!(render(r"\frac{1}{", false).is_err() || render(r"\frac{1}{", false).is_ok(), "broken LaTeX never panics");
    }

    /// MiTeX's definitions load with this Typst (they were written for an older one).
    #[test]
    fn mitex_definitions_load() {
        let world = MathWorld { main: Source::new(file_id("/main.typ"), "#import \"/mitex/specs/mod.typ\": mitex-scope\n#mitex-scope.len()".into()) };
        if let Err(errors) = typst::compile::<PagedDocument>(&world).output {
            let at = |e: &typst::diag::SourceDiagnostic| {
                let id = e.span.id();
                let src = id.and_then(|id| world.source(id).ok());
                let line = src.as_ref().and_then(|s| typst::WorldExt::range(&world, e.span).map(|r| s.text()[..r.start].lines().count()));
                format!("{:?}:{:?}: {}", id.map(|i| i.vpath().get_with_slash().to_string()), line, e.message)
            };
            panic!("{}", errors.iter().map(at).collect::<Vec<_>>().join("\n"));
        }
    }

    #[test]
    fn strings_reach_typst_as_they_are() {
        assert_eq!(literal(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(literal("x\ny"), r#""x\ny""#);
    }
}
