# Structs, field access, and method calls

struct Point { x: float, y: float }

impl Point {
    fn distance(self) {
        return (self.x * self.x + self.y * self.y)
    }

    fn translate(self, dx: float, dy: float) {
        return Point { x: self.x + dx, y: self.y + dy }
    }
}

let p = Point { x: 3.0, y: 4.0 }
show("Point:")
show(p)
show("x field:")
show(p.x)
show("y field:")
show(p.y)
show("distance squared:")
show(p.distance())

let p2 = p.translate(1.0, 2.0)
show("Translated point:")
show(p2)

# Struct with different field types
struct Rect { w: float, h: float }

impl Rect {
    fn area(self) {
        return self.w * self.h
    }
}

let r = Rect { w: 10.0, h: 5.0 }
show("Rectangle area:")
show(r.area())
