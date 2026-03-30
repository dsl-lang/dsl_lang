# 04_structs_enums.dsl
# Structs, impl blocks, enums/ADTs, pattern matching on variants

# ── Struct: Vector2D ──
struct Vec2 { x: float, y: float }

impl Vec2 {
    fn length_sq(self) {
        self.x * self.x + self.y * self.y
    }

    fn add(self, other) {
        Vec2 { x: self.x + other.x, y: self.y + other.y }
    }

    fn scale(self, s) {
        Vec2 { x: self.x * s, y: self.y * s }
    }

    fn dot(self, other) {
        self.x * other.x + self.y * other.y
    }
}

let u = Vec2 { x: 3.0, y: 4.0 }
let v = Vec2 { x: 1.0, y: 2.0 }

show("u = ({u.x}, {u.y})")
show("v = ({v.x}, {v.y})")
show("|u|² = {u.length_sq()}")
show("u + v = ({u.add(v).x}, {u.add(v).y})")
show("u · v = {u.dot(v)}")
show("u * 2 = ({u.scale(2.0).x}, {u.scale(2.0).y})")

# ── Struct: Rectangle ──
struct Rect { w: float, h: float }

impl Rect {
    fn area(self)      { self.w * self.h }
    fn perimeter(self) { 2.0 * (self.w + self.h) }
    fn is_square(self) { self.w == self.h }
}

let r = Rect { w: 6.0, h: 4.0 }
show("Rect {r.w}x{r.h}: area={r.area()}, perimeter={r.perimeter()}, square={r.is_square()}")

# ── Enum: Shape ──
enum Shape {
    Circle(float),
    Rectangle(float, float),
    Triangle(float, float, float),
}

fn shape_area(s) {
    match s {
        Shape::Circle(r)           -> 3.14159 * r * r,
        Shape::Rectangle(w, h)     -> w * h,
        Shape::Triangle(a, b, c)   -> {
            # Heron's formula
            let sp = (a + b + c) / 2.0
            (sp * (sp - a) * (sp - b) * (sp - c))
        },
    }
}

fn shape_name(s) {
    match s {
        Shape::Circle(_)        -> "Circle",
        Shape::Rectangle(_, _)  -> "Rectangle",
        Shape::Triangle(_, _, _)-> "Triangle",
    }
}

let shapes = [
    Shape::Circle(5.0),
    Shape::Rectangle(4.0, 6.0),
    Shape::Triangle(3.0, 4.0, 5.0),
]

show("Shape areas:")
for sh in shapes {
    show("  {shape_name(sh)}: area ≈ {shape_area(sh)}")
}

# ── Option type ──
fn safe_div(a, b) {
    if b == 0.0 {
        Option::None
    } else {
        Option::Some(a / b)
    }
}

let r1 = safe_div(10.0, 2.0)
let r2 = safe_div(10.0, 0.0)

match r1 {
    Some(v) -> show("10 / 2 = {v}"),
    None    -> show("Division error"),
}
match r2 {
    Some(v) -> show("10 / 0 = {v}"),
    None    -> show("10 / 0 = undefined (division by zero caught)"),
}
