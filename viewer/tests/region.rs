// SPDX-License-Identifier: AGPL-3.0-only
#[path = "../src/manager/region.rs"]
mod region;

use region::{Picture, Region};
use serde_json::json;

#[test]
fn reverse_drag_stays_on_the_same_pixels_across_zoom_pan_and_resize() {
    let photo = Picture {
        left: 80.,
        top: 10.,
        width: 800.,
        height: 400.,
    };
    let start = photo.local(680., 310., true).unwrap();
    let end = photo.local(280., 60., false).unwrap();
    let area = Region::between(start, end);
    assert_eq!(area, Region::between(end, start));
    let web = json!({"id":"m1","kind":"area","text":"远山","region":area});
    let saved = Region::read(&web).unwrap();
    assert_eq!(
        saved,
        Region {
            x: 0.25,
            y: 0.125,
            width: 0.5,
            height: 0.625
        }
    );
    let zoom = Picture {
        left: -320.,
        top: -95.,
        width: 1600.,
        height: 800.,
    };
    let mapped = zoom.project(saved);
    assert_eq!(
        (mapped.left, mapped.top, mapped.width, mapped.height),
        (80., 5., 800., 500.)
    );
    assert_eq!(zoom.local(mapped.left, mapped.top, true), Some(end));
    assert!(mapped.large_enough());
}

#[test]
fn reject_letterbox_clicks_small_drags_invalid_metadata_and_time_notes() {
    let p = Picture {
        left: 80.,
        top: 30.,
        width: 360.,
        height: 360.,
    };
    assert_eq!(p.local(79., 100., true), None);
    assert_eq!(p.local(92., f32::NAN, false), None);
    assert_eq!(p.local(18., 500., false), Some([0., 1.]));
    assert_eq!(Picture { height: 0., ..p }.local(180., 30., false), None);
    assert!(
        !p.project(Region::between([0., 0.], [0.01, 0.5]))
            .large_enough()
    );
    let mut mark = json!({"id":"m","text":"note","kind":"time","time":0.6,
        "region":{"x":0.0,"y":0.2,"width":1.0,"height":0.8}});
    assert!(Region::read(&mark).is_none());
    mark["kind"] = "area".into();
    assert!(Region::read(&mark).is_some());
    for (key, v) in [("x", -0.2), ("y", 0.8), ("width", 0.), ("height", 1.02)] {
        let mut invalid = mark.clone();
        invalid["region"][key] = v.into();
        assert!(Region::read(&invalid).is_none());
    }
}
