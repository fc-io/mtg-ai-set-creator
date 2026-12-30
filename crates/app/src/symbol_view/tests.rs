use super::{Arc, ArtBackend, ArtRequest, Path, Result, SymbolView, import_file, set_symbol};
use crate::art::{Generated, GeneratedImage};
use gpui_kit::TestAppContext;

#[test]
fn an_mse_symbol_keeps_its_original_for_export() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mse/tests/fixtures/symbols/godspine.mse-symbol");
    let svg = import_file(&path).unwrap();
    assert!(svg.contains("class=\"outline\""));
    assert_eq!(mse::symbol::svg::original(&svg).as_deref(), Some(std::fs::read_to_string(path).unwrap().as_str()));
}

struct Painter;
impl ArtBackend for Painter {
    fn name(&self) -> &str {
        "Test painter"
    }
    fn generate(&self, request: ArtRequest) -> futures::future::BoxFuture<'static, Result<Generated>> {
        Box::pin(async move {
            assert_eq!(request.n, 1);
            assert_eq!(request.aspect, 1.);
            assert!(request.prompt(0).contains("crescent") && request.prompt(0).contains("black ink"));
            let img = image::GrayImage::from_fn(128, 128, |x, y| {
                let d = (x as i32 - 64).pow(2) + (y as i32 - 64).pow(2);
                image::Luma([if (500..2500).contains(&d) { 0u8 } else { 255 }])
            });
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png)?;
            Ok(vec![GeneratedImage { bytes: out.into_inner() }].into())
        })
    }
}

#[gpui_kit::test]
fn one_generated_shape_shows_as_five_rarities(cx: &mut TestAppContext) {
    use gpui_kit::AppContext as _;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name='Moon'\ncode='MOON'").unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let mut entity = None;
    cx.add_window(|window, cx| {
        let view = cx.new(|cx| SymbolView::new(root.to_path_buf(), window, cx));
        entity = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let view = entity.unwrap();
    view.update(cx, |v, cx| v.generate("crescent".into(), Arc::new(Painter), cx));
    cx.run_until_parked();
    let rel = view.read_with(cx, |v, _| v.selected.clone().unwrap_or_else(|| panic!("{:?}", v.message)));
    assert!(set_symbol::resolved(root, &card::project::load_set(root).unwrap()).is_none());
    let mut colors = std::collections::BTreeSet::new();
    for (rarity, _) in crate::symbol_preview::RARITIES {
        let image = card_render::set_symbol_preview(root, &root.join(&rel), rarity, 2.).unwrap();
        assert_eq!(image.get_pixel(image.width() / 2, image.height() / 2).0[3], 0, "the hole is clear");
        colors.insert(image.get_pixel(image.width() / 2, image.height() / 4).0);
    }
    assert_eq!(colors.len(), 5);
}
