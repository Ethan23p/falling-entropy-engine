/// A position in the sim's own space, where adjacent cells sit one unit apart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos {
    pub x: f32,
    pub y: f32,
}

impl Pos {
    pub const fn new(x: f32, y: f32) -> Pos {
        Pos { x, y }
    }

    pub fn distance(self, other: Pos) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

impl Pos {
    pub fn dot(self, other: Pos) -> f32 {
        self.x * other.x + self.y * other.y
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// The unit vector along this one, or zero when it has no direction.
    pub fn unit(self) -> Pos {
        let l = self.length();
        if l > 1e-9 { self * (1.0 / l) } else { Pos::default() }
    }

    /// This vector, no longer than `most`.
    pub fn at_most(self, most: f32) -> Pos {
        let l = self.length();
        if l > most { self * (most / l) } else { self }
    }
}

impl std::ops::Add for Pos {
    type Output = Pos;
    fn add(self, o: Pos) -> Pos {
        Pos::new(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Pos {
    type Output = Pos;
    fn sub(self, o: Pos) -> Pos {
        Pos::new(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f32> for Pos {
    type Output = Pos;
    fn mul(self, k: f32) -> Pos {
        Pos::new(self.x * k, self.y * k)
    }
}

impl std::ops::AddAssign for Pos {
    fn add_assign(&mut self, o: Pos) {
        *self = *self + o;
    }
}

impl std::ops::SubAssign for Pos {
    fn sub_assign(&mut self, o: Pos) {
        *self = *self - o;
    }
}
