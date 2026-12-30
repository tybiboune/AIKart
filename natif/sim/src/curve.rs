//! Closed Catmull-Rom curve with arc-length parameterisation (t = 0..1 proportional to distance).
use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CurveKind {
    /// Uniform, with a tension
    Uniform(f32),
    /// Centripetal: never overshoots on unevenly spaced points
    Centripetal,
}

#[derive(Clone, Debug)]
pub struct Curve {
    points: Vec<Vec3>,
    kind: CurveKind,
    lengths: Vec<f32>,
    pub length: f32,
}

fn cubic(x0: f32, x1: f32, t0: f32, t1: f32, t: f32) -> f32 {
    let c2 = -3.0 * x0 + 3.0 * x1 - 2.0 * t0 - t1;
    let c3 = 2.0 * x0 - 2.0 * x1 + t0 + t1;
    x0 + t0 * t + c2 * t * t + c3 * t * t * t
}

impl Curve {
    pub fn new(points: Vec<Vec3>, kind: CurveKind) -> Self {
        let mut curve = Self { points, kind, lengths: vec![], length: 0.0 };
        curve.measure(2000);
        let divisions = (curve.length * 1.5) as usize;
        if divisions > 2000 {
            curve.measure(divisions);
        }
        curve
    }
    fn measure(&mut self, divisions: usize) {
        let mut lengths = Vec::with_capacity(divisions + 1);
        lengths.push(0.0);
        let mut last = self.raw(0.0);
        let mut sum = 0.0f64;
        for i in 1..=divisions {
            let p = self.raw(i as f32 / divisions as f32);
            sum += p.distance(last) as f64;
            lengths.push(sum as f32);
            last = p;
        }
        self.length = sum as f32;
        self.lengths = lengths;
    }
    /// Point at the raw curve parameter
    fn raw(&self, t: f32) -> Vec3 {
        let l = self.points.len();
        let p = l as f32 * t;
        let int = p.floor();
        let w = p - int;
        let i = int as usize + l;
        let at = |k: usize| self.points[k % l];
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let (t1, t2) = match self.kind {
            CurveKind::Uniform(tension) => ((p2 - p0) * tension, (p3 - p1) * tension),
            CurveKind::Centripetal => {
                let mut dt0 = p0.distance_squared(p1).powf(0.25);
                let mut dt1 = p1.distance_squared(p2).powf(0.25);
                let mut dt2 = p2.distance_squared(p3).powf(0.25);
                if dt1 < 1e-4 {
                    dt1 = 1.0;
                }
                if dt0 < 1e-4 {
                    dt0 = dt1;
                }
                if dt2 < 1e-4 {
                    dt2 = dt1;
                }
                let t1 = (p1 - p0) / dt0 - (p2 - p0) / (dt0 + dt1) + (p2 - p1) / dt1;
                let t2 = (p2 - p1) / dt1 - (p3 - p1) / (dt1 + dt2) + (p3 - p2) / dt2;
                (t1 * dt1, t2 * dt1)
            }
        };
        Vec3::new(
            cubic(p1.x, p2.x, t1.x, t2.x, w),
            cubic(p1.y, p2.y, t1.y, t2.y, w),
            cubic(p1.z, p2.z, t1.z, t2.z, w),
        )
    }
    /// Distance share (0..1) to raw curve parameter
    fn to_raw(&self, u: f32) -> f32 {
        let n = self.lengths.len();
        let target = u * self.length;
        let k = self.lengths.partition_point(|&l| l <= target).clamp(1, n - 1);
        let (a, b) = (self.lengths[k - 1], self.lengths[k]);
        let f = if b > a { ((target - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 };
        ((k - 1) as f32 + f) / (n - 1) as f32
    }
    pub fn point(&self, t: f32) -> Vec3 {
        self.raw(self.to_raw(t.rem_euclid(1.0)).min(0.999_999_9))
    }
    pub fn tangent(&self, t: f32) -> Vec3 {
        let r = self.to_raw(t.rem_euclid(1.0));
        let d = 0.0002;
        (self.raw((r + d).rem_euclid(1.0)) - self.raw((r - d).rem_euclid(1.0))).normalize_or(Vec3::Z)
    }
    /// Horizontal tangent (unit length)
    pub fn heading(&self, t: f32) -> Vec3 {
        let mut v = self.tangent(t);
        v.y = 0.0;
        v.normalize_or(Vec3::Z)
    }
}
/// Horizontal unit vector to the left of a heading
pub fn left_of(heading: Vec3) -> Vec3 {
    Vec3::new(heading.z, 0.0, -heading.x).normalize_or(Vec3::X)
}
