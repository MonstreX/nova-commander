use super::*;

fn view(area: (u32, u32)) -> View {
    View {
        area,
        ..View::default()
    }
}

#[test]
fn fit_takes_the_smaller_ratio_and_fill_the_larger() {
    let mut v = view((80, 50));
    assert_eq!(v.zoom_of((160, 50)), 0.5);
    v.auto = Auto::Fill;
    assert_eq!(v.zoom_of((160, 50)), 1.0);
    v.auto = Auto::Off;
    v.zoom = 3.0;
    assert_eq!(v.zoom_of((160, 50)), 3.0);
}

#[test]
fn a_smaller_picture_sits_in_the_middle_and_does_not_scroll() {
    let mut v = view((80, 50));
    v.set_zoom(1.0, (40, 10));
    assert_eq!(v.placed((40, 10)), ((20.0, 20.0), (40.0, 10.0)));
    assert!(!v.scroll((1, 1), (40, 10)));
    assert_eq!(v.center, (0.0, 0.0));
}

#[test]
fn scrolling_moves_a_sixteenth_and_stops_at_the_edges() {
    let mut v = view((160, 32));
    v.set_zoom(1.0, (320, 64));
    assert!(v.scroll((1, 0), (320, 64)));
    assert_eq!(v.center, (-10.0, 0.0));
    assert!(v.scroll((0, 1), (320, 64)));
    assert_eq!(v.center, (-10.0, -2.0));
    for _ in 0..20 {
        v.scroll((1, 1), (320, 64));
    }
    assert_eq!(v.center, (-80.0, -16.0));
    assert!(!v.scroll((1, 1), (320, 64)));
    assert_eq!(v.placed((320, 64)).0, (-160.0, -32.0));
}

#[test]
fn dragging_is_kept_inside() {
    let mut v = view((100, 100));
    v.set_zoom(2.0, (100, 100));
    assert!(v.drag((30.0, -500.0), (100, 100)));
    assert_eq!(v.center, (30.0, -50.0));
    assert!(!v.drag((0.0, -1.0), (100, 100)));
}

#[test]
fn the_levels_step_from_the_zoom_drawn() {
    let mut v = view((80, 50));
    v.step(true, (100, 100));
    assert_eq!(v.auto, Auto::Off);
    assert_eq!(v.zoom, 0.75);
    v.step(true, (100, 100));
    assert_eq!(v.zoom, 1.0);
    v.step(false, (100, 100));
    v.step(false, (100, 100));
    assert_eq!(v.zoom, 0.5);
    v.set_zoom(100.0, (100, 100));
    v.step(true, (100, 100));
    assert_eq!(v.zoom, 100.0);
    v.set_zoom(0.001, (100, 100));
    assert_eq!(v.zoom, 0.01);
}

#[test]
fn zooming_keeps_the_point_at_the_centre() {
    let mut v = view((10, 10));
    v.set_zoom(1.0, (100, 100));
    v.center = (20.0, -10.0);
    v.set_zoom(2.0, (100, 100));
    assert_eq!(v.center, (40.0, -20.0));
}

#[test]
fn grey_slash_toggles_auto_and_100() {
    let mut v = view((80, 50));
    v.center = (5.0, 5.0);
    v.toggle_auto((800, 500));
    assert_eq!(v.auto, Auto::Off);
    assert_eq!(v.zoom, 1.0);
    assert_eq!(v.center, (0.0, 0.0));
    v.toggle_auto((800, 500));
    assert_eq!(v.auto, Auto::Fit);
}

#[test]
fn grey_star_cycles_fit_fill_100() {
    let mut v = view((80, 50));
    v.cycle((160, 50));
    assert_eq!(v.auto, Auto::Fill);
    v.cycle((160, 50));
    assert_eq!(v.auto, Auto::Off);
    assert_eq!(v.zoom, 1.0);
    v.cycle((160, 50));
    assert_eq!(v.auto, Auto::Fit);
    assert_eq!(v.percent((160, 50)), 50);
}

#[test]
fn the_automatic_zoom_keeps_within_its_bounds() {
    let mut v = view((80, 50));
    v.min = Some(0.75);
    assert_eq!(v.zoom_of((160, 50)), 0.75);
    v.max = Some(1.0);
    assert_eq!(v.zoom_of((8, 5)), 1.0);
    v.auto = Auto::Off;
    v.zoom = 3.0;
    assert_eq!(v.zoom_of((8, 5)), 3.0);
    assert_eq!(v.level(true, (8, 5)), Some(4.0));
    v.zoom = 100.0;
    assert_eq!(v.level(true, (8, 5)), None);
}

#[test]
fn free_positioning_lets_the_picture_leave_the_area() {
    let mut v = view((10, 10));
    v.set_zoom(1.0, (4, 4));
    assert!(!v.scroll((1, 0), (4, 4)));
    v.free = true;
    assert!(v.drag((-100.0, 0.0), (4, 4)));
    assert_eq!(v.center, (-7.0, 0.0));
}

#[test]
fn the_wheel_zooms_by_the_mouse_zoom_mode() {
    let size = (100, 100);
    let start = || {
        let mut v = view((10, 10));
        v.set_zoom(1.0, size);
        v
    };
    let mut v = start();
    v.zoom_at(2.0, (7.0, 5.0), MouseZoom::ToCenter, size);
    assert_eq!((v.zoom, v.center), (2.0, (0.0, 0.0)));
    let mut v = start();
    v.zoom_at(2.0, (7.0, 5.0), MouseZoom::CenterPoint, size);
    assert_eq!(v.center, (-4.0, 0.0));
    let mut v = start();
    v.zoom_at(2.0, (7.0, 5.0), MouseZoom::HoldPoint, size);
    assert_eq!(v.center, (-2.0, 0.0));
}
