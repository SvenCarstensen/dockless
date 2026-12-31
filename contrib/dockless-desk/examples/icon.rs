fn main() {
    for name in ["AppIcon", "Menu"] {
        let data = std::fs::read(format!("assets/{name}.svg")).unwrap();
        let tree = resvg::usvg::Tree::from_data(&data, &Default::default()).unwrap();
        let size = tree.size().to_int_size();
        let mut canvas = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
        resvg::render(&tree, Default::default(), &mut canvas.as_mut());
        canvas.save_png(format!("assets/{name}.png")).unwrap();
    }
}
