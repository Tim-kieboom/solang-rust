use crate::define_tagged_enum;

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq)]
    enum Shape => ShapeTag {
        Empty,
        /// a circle
        Circle(f32),
        Pair(u8, #[allow(dead_code)] u8),
        Rect { w: f32, h: f32 },
    }
}

#[test]
fn a_value_maps_to_the_tag_of_its_variant() {
    assert_eq!(Shape::Empty.tag(), ShapeTag::Empty);
    assert_eq!(Shape::Circle(1.0).tag(), ShapeTag::Circle);
    assert_eq!(Shape::Pair(1, 2).tag(), ShapeTag::Pair);
    assert_eq!(Shape::Rect { w: 1.0, h: 2.0 }.tag(), ShapeTag::Rect);
}

#[test]
fn the_tag_ignores_the_payload() {
    assert_eq!(Shape::Circle(1.0).tag(), Shape::Circle(9.0).tag());
    assert_ne!(Shape::Circle(1.0).tag(), Shape::Empty.tag());
}

#[test]
fn every_tag_is_listed_in_order_and_prints_as_its_name() {
    assert_eq!(
        ShapeTag::ALL,
        [
            ShapeTag::Empty,
            ShapeTag::Circle,
            ShapeTag::Pair,
            ShapeTag::Rect
        ]
    );
    assert_eq!(ShapeTag::Rect.to_string(), "Rect");
}
