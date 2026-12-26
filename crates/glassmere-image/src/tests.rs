//! The guards that no file can reach in the same way twice: a decoder that
//! panics, and a size that overflows.
use super::*;
use std::io::Cursor;
use std::sync::mpsc::channel;

#[test]
fn a_panic_inside_a_decoder_is_an_error() {
    let error = guarded(|| panic!("a hostile file")).unwrap_err();
    assert!(matches!(error, ImageError::Panicked), "{error:?}");
    assert!(error.to_string().contains("panicked"), "{error}");
    // What does not panic goes through as it is.
    assert!(matches!(
        guarded(|| Err(ImageError::Empty)),
        Err(ImageError::Empty)
    ));
    assert!(guarded(|| Image::from_rgba8(1, 1, vec![0; 4]).ok_or(ImageError::Empty)).is_ok());
}

fn picture() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbaImage::new(3, 2)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

/// A decoder that panics on the bytes `hostile` and decodes the rest.
fn decoder(bytes: &[u8]) -> Result<Image, ImageError> {
    guarded(|| {
        if bytes == b"hostile" {
            panic!("a decoder bug");
        }
        decode(bytes)
    })
}

#[test]
fn the_loader_answers_the_files_after_one_that_panics_a_decoder() {
    let directory =
        std::env::temp_dir().join(format!("glassmere-image-panic-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let (bad, good) = (directory.join("hostile.png"), directory.join("good.png"));
    std::fs::write(&bad, b"hostile").unwrap();
    std::fs::write(&good, picture()).unwrap();

    let (woken, wakes) = channel();
    let loader = Loader::start(move || woken.send(()).unwrap(), decoder);
    loader.request(bad.clone());
    loader.request(good.clone());
    for _ in 0..2 {
        wakes.recv_timeout(Duration::from_secs(20)).unwrap();
    }
    let finished: Vec<_> = loader.finished().collect();
    assert_eq!(finished[0].0, bad);
    let ImageError::File { source, .. } = finished[0].1.as_ref().unwrap_err() else {
        panic!("{:?}", finished[0].1);
    };
    assert!(matches!(**source, ImageError::Panicked), "{source:?}");
    assert!(
        finished[0]
            .1
            .as_ref()
            .unwrap_err()
            .to_string()
            .contains("hostile.png")
    );
    assert_eq!(finished[1].0, good);
    assert!(finished[1].1.is_ok());
    std::fs::remove_dir_all(&directory).unwrap();
}

/// A decoder that fails with the name of the thread it ran on.
fn names_its_thread(_: &[u8]) -> Result<Image, ImageError> {
    let thread = std::thread::current();
    Err(ImageError::TooLarge(
        thread.name().unwrap_or_default().to_owned(),
    ))
}

#[test]
fn the_loader_decodes_on_a_thread_of_its_own() {
    let directory =
        std::env::temp_dir().join(format!("glassmere-image-thread-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("any.png");
    std::fs::write(&path, picture()).unwrap();

    let (woken, wakes) = channel();
    let loader = Loader::start(move || woken.send(()).unwrap(), names_its_thread);
    loader.request(path);
    wakes.recv_timeout(Duration::from_secs(20)).unwrap();
    let (_, result) = loader.finished().next().unwrap();
    let ImageError::File { source, .. } = result.unwrap_err() else {
        panic!("not a file error");
    };
    let ImageError::TooLarge(thread) = *source else {
        panic!("not the decoder's error");
    };
    assert_eq!(thread, "glassmere-image");
    assert_ne!(Some(thread.as_str()), std::thread::current().name());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_animation_size_does_not_wrap_around() {
    // 2^61 pixels of 8 bytes are 2^64: counted without a carry, that is no bytes at all.
    assert!(!animation_fits(1 << 31, 1 << 30));
    // 2048 by 2048 pixels, twice over, are exactly the 32 MiB.
    assert!(animation_fits(2048, 2048));
    assert!(!animation_fits(2049, 2048));
}

#[test]
fn the_limits_are_inclusive_and_do_not_wrap() {
    // 256 MiB of RGBA is 8192 by 8192, and a byte more is not.
    assert!(fits(8192, 8192, 4));
    assert!(!fits(8192, 8193, 4));
    assert!(fits(16_384, 16_384, 1));
    assert!(!fits(16_384, 16_385, 1));
    assert!(!fits(16_385, 1, 1));
    // The side is looked at first, so what would not fit a count is not multiplied.
    assert!(!fits(u32::MAX, u32::MAX, 8));
    assert!(!fits(u32::MAX, 1, 4));
}

/// What `usvg` makes of an SVG.
fn converted(text: &str) -> String {
    usvg::Tree::from_str(text, &usvg::Options::default(), &usvg::Resolvers::default())
        .unwrap()
        .to_string(&usvg::WriteOptions::default())
}

// `usvg` can apply a style sheet too, and takes minutes for some.
#[test]
fn a_style_sheet_makes_the_picture_that_usvg_makes_of_it() {
    let picture = |sheet: &str| {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9">{sheet}<pattern id="p" width="1" height="1"><path d="M0 0H1V1"/></pattern><g class="a b" id="one"><rect id="two" width="1" height="1"/><!-- x --> x <circle r="1" class='b  c-d' data-k="v-w"/><path d="M0 0H2V2" class="í î" style = 'stroke:blue; fill:lime!important'/></g><rect id="i-j" class="a" fill="#010203" width="2" height="1"/></svg>"##
        )
    };
    let plain = converted(&picture(""));
    let check = |sheet: &str, shows| {
        let text = picture(sheet);
        let expected = converted(&text);
        assert_eq!(expected != plain, shows, "{sheet}");
        let applied = |text: &str| {
            let (mut styled, steps) = (None, Steps::new());
            parse_checked(text, &mut styled, &steps, 1, MAX_SVG_DEPTH).unwrap();
            styled
        };
        let styled = applied(&text).unwrap_or(text);
        assert_eq!(converted(&styled), expected, "{sheet}\n{styled}");
        assert_eq!(applied(&styled), None, "a style sheet is left");
    };
    for (css, shows) in [
        // What picks an element.
        ("rect{fill:red}", true),
        ("*{fill:red}", true),
        ("#two{fill:red}", true),
        (".b{fill:red}", true),
        ("g.a.b#one rect{fill:red}", true),
        ("svg circle{fill:red}", true),
        ("svg>g>circle{fill:red}", true),
        ("svg>circle{fill:red}", false),
        ("g rect+circle+path{stroke:red!important}", true),
        ("rect+path{stroke:red!important}", false),
        ("svg g g path,g svg *{stroke:red!important}", false),
        ("[id]{fill:red}", true),
        ("[id=two]{fill:red}", true),
        ("[class=\"a b\"] rect{fill:red}", true),
        ("[class=b]{fill:red}", false),
        ("[class~='c-d']{fill:red}", true),
        ("[class~=c]{fill:red}", false),
        ("[data-k|=v],[id|='i-j']{fill:red}", true),
        ("[data-k|=v-],[id|=tw]{fill:red}", false),
        ("rect:first-child{fill:red}", true),
        ("circle:first-child{fill:red}", false),
        ("rect:hover,rect:lang(en){fill:red}", false),
        ("[href]{fill:red}", false),
        (".î{stroke:red!important}", true),
        (".í{stroke:red!important}", false),
        // Which of two rules wins.
        ("rect{fill:red}rect{fill:lime}", true),
        ("#two{fill:red}g rect{fill:lime}", true),
        ("[id=two]{fill:red}.a rect{fill:lime}", true),
        (".a rect{fill:red}g rect{fill:lime}rect{fill:blue}", true),
        ("rect{fill:red!important}#two{fill:lime}", true),
        ("path{fill:red;stroke:red}", false),
        ("path{fill:red!important}path{fill:blue!important}", true),
        ("path{fill:red;stroke:red ! /**/ important}", true),
        // What is skipped, and where it goes on after a mistake.
        ("/*{*/rect/**/{/*}*/fill/*:*/:/*;*/red/**/;/**/}", true),
        ("g /**/ > /**/ rect{fill:red}", true),
        ("@import 'x';@media y{rect{fill:red}}circle{fill:red}", true),
        ("@media y{rect{fill:red}}", false),
        ("rect:x , circle{fill:red}", true),
        ("rect:lang( )x,circle{fill:red}", false),
        ("[id~,circle{fill:red}", true),
        ("rect~circle,circle{fill:red}", false),
        ("[id~two],[id^=two]{fill:red}circle{fill:lime}", true),
        ("rect:not(.a){fill:red}", false),
        ("rect{fill red;stroke:blue}circle{fill:red}", true),
        ("rect{fill:red;stroke}circle{fill:red}g{stroke:red}", true),
        ("rect{{fill:red}}circle{fill:red}g{stroke:red}", true),
        ("}rect{fill:red}circle{fill:red}", true),
        ("rect{fill:red", true),
        ("rect{fill:red}/*circle{fill:red}", true),
        ("rect{}circle{fill:}", false),
        // What a value can be.
        ("rect{fill:#f00;;stroke:rgb(1, 2, 3)}", true),
        ("rect{fill:url( #p ) red;stroke:url('#p')}", true),
        (
            "rect{stroke:red;stroke-dasharray:1 .5,50%;stroke-width:2px}",
            true,
        ),
        ("rect{stroke-width:1 /*;*/ 2;stroke:red}", true),
        ("path{stroke:#12%}", false),
        ("rect{font-family:\"<&\";fill:red}", true),
        ("rect{*fill:red}", true),
        ("rect{font:9px 'a;b}\\'';fill:red}", true),
        ("rect{fill:a(b(c)d);stroke:red}circle{fill:red}", true),
    ] {
        let escaped = css.replace('&', "&amp;").replace('<', "&lt;");
        check(&format!("<style>{escaped}</style>"), shows);
        check(
            &format!("<style type='Text/CSS'><![CDATA[{css}]]></style>"),
            shows,
        );
    }
    let two = "<style>#two{fill:red}</style><style type='' id='i'>*{fill:lime}</style>";
    check(two, true);
    check("<style type='text/less'>rect{fill:red}</style>", false);
    check("<style/>", false);
}

/// Fonts where `a` falls back to face 1 and nothing else is found, and that
/// count the searches.
struct Searched(AtomicU32);

impl usvg::FontResolver for Searched {
    fn select_font(&self, _: &usvg::Font) -> Option<usvg::FontKey> {
        None
    }

    fn select_fallback(
        &self,
        c: char,
        _: &usvg::Font,
        _: &[usvg::FontKey],
    ) -> Option<usvg::FontKey> {
        self.0.fetch_add(1, Ordering::Relaxed);
        (c == 'a').then_some(usvg::FontKey(1))
    }

    fn load(&self, _: usvg::FontKey) -> Option<usvg::FontData> {
        None
    }
}

#[test]
fn a_fallback_font_is_searched_for_once() {
    use usvg::{FontKey, FontResolver};

    // Only `usvg` can make a `Font`.
    struct Spec(OnceLock<usvg::Font>);
    impl FontResolver for Spec {
        fn select_font(&self, font: &usvg::Font) -> Option<FontKey> {
            self.0.get_or_init(|| font.clone());
            None
        }
        fn select_fallback(&self, _: char, _: &usvg::Font, _: &[FontKey]) -> Option<FontKey> {
            None
        }
        fn load(&self, _: FontKey) -> Option<usvg::FontData> {
            None
        }
    }
    let spec = Spec(OnceLock::new());
    let resolvers = usvg::Resolvers {
        font: &spec,
        ..usvg::Resolvers::default()
    };
    let text =
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><text>a</text></svg>"#;
    usvg::Tree::from_str(text, &usvg::Options::default(), &resolvers).unwrap();
    let font = spec.0.get().unwrap();

    let fonts = Remembered::new(Searched(AtomicU32::new(0)));
    let searches = || fonts.fonts.0.load(Ordering::Relaxed);
    let (first, second) = (FontKey(0), FontKey(2));
    for _ in 0..3 {
        assert_eq!(fonts.select_fallback('a', font, &[first]), Some(FontKey(1)));
        assert_eq!(fonts.select_fallback('b', font, &[first]), None);
    }
    assert_eq!(searches(), 2);
    // Other fonts in use can have another answer.
    fonts.select_fallback('a', font, &[second]);
    fonts.select_fallback('a', font, &[first, second]);
    assert_eq!(searches(), 4);
    // A document cannot make the memory grow without end.
    for c in ('\u{4E00}'..).take(MAX_FALLBACKS + 1) {
        fonts.select_fallback(c, font, &[first]);
    }
    assert!(fonts.fallbacks().len() <= MAX_FALLBACKS);
}
