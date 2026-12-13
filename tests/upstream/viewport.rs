use forge_native::viewport::width_correction as correction;
const LAND: (f32, f32) = (480., 270.);
const PORT: (f32, f32) = (270., 480.);
const DEVICES: [(f32, f32); 15] = [
    (1280., 720.),
    (1920., 1080.),
    (1920., 1200.),
    (3440., 1440.),
    (2048., 1536.),
    (2388., 1668.),
    (1334., 750.),
    (2556., 1179.),
    (2340., 1080.),
    (2520., 1080.),
    (2268., 832.),
    (2316., 904.),
    (2176., 1812.),
    (2208., 1840.),
    (1000., 1000.),
];
fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= 0.0001,
        "{actual} vs {expected}"
    );
}
fn ratio(world: (f32, f32), screen: (f32, f32), tooltip: bool) {
    let aspect = 488. / 680.;
    let c = correction(world, screen);
    let (w, h) = if tooltip {
        (100. * aspect, 100. / c)
    } else {
        (100. * aspect * c, 100.)
    };
    near((w * screen.0 / world.0) / (h * screen.1 / world.1), aspect);
}
#[test]
fn sameAspectNeedsNoCorrection() {
    for screen in [DEVICES[0], DEVICES[1]] {
        near(correction(LAND, screen), 1.);
    }
}
#[test]
fn widerScreenShrinksWidth() {
    near(correction(LAND, (2400., 1080.)), (16. / 9.) / (20. / 9.));
}
#[test]
fn narrowerScreenWidensWidth() {
    near(correction(LAND, (1024., 768.)), (16. / 9.) / (4. / 3.));
}
#[test]
fn correctedCardKeepsRatioOnScreen() {
    ratio(LAND, (2400., 1080.), false);
}
#[test]
fn invalidSizesFallBackToNoCorrection() {
    near(correction(LAND, (0., 0.)), 1.);
}
#[test]
fn cardKeepsRatioInLandscape() {
    for screen in DEVICES {
        ratio(LAND, screen, false);
    }
}
#[test]
fn cardKeepsRatioInPortrait() {
    for (w, h) in DEVICES {
        ratio(PORT, (h, w), false);
    }
}
#[test]
fn tooltipKeepsRatioInPortrait() {
    for (w, h) in DEVICES {
        ratio(PORT, (h, w), true);
    }
}
#[test]
fn wideScreensShrinkAndNarrowScreensWiden() {
    for (w, h) in DEVICES {
        let c = correction(LAND, (w, h));
        if (w / h - 16. / 9.).abs() < 0.0001 {
            near(c, 1.);
        } else {
            assert_eq!(c < 1., w / h > 16. / 9.);
        }
    }
}
#[test]
fn correctionStaysInUsableRange() {
    for (w, h) in DEVICES {
        for c in [correction(LAND, (w, h)), correction(PORT, (h, w))] {
            assert!(c > 0.5 && c < 2.);
        }
    }
}
#[test]
fn rotatingTheDeviceInvertsTheCorrection() {
    for (w, h) in DEVICES {
        near(correction(LAND, (w, h)) * correction(PORT, (h, w)), 1.);
    }
}
#[test]
fn xperia21by9IsExactlySixteenOverTwentyOne() {
    near(correction(LAND, (2520., 1080.)), 16. / 21.);
    near(correction(PORT, (1080., 2520.)), 21. / 16.);
}
#[test]
fn ipad4by3() {
    near(correction(LAND, (2048., 1536.)), 4. / 3.);
    near(correction(PORT, (1536., 2048.)), 3. / 4.);
}
#[test]
fn foldInnerScreenIsAlmostSquare() {
    let l = correction(LAND, (2176., 1812.));
    let p = correction(PORT, (1812., 2176.));
    assert!(l > 1.4 && l < 1.5);
    assert!(p > 0.65 && p < 0.7);
}
#[test]
fn foldCoverScreenIsTheTallestCase() {
    let l = correction(LAND, (2268., 832.));
    let p = correction(PORT, (832., 2268.));
    assert!(l > 0.6 && l < 0.7);
    assert!(p > 1.5 && p < 1.6);
}
