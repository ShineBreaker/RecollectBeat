//! Homogeneous transforms of the planar shapes used by AFP. A placed 3D plane retains
//! its depth through affine child transforms and perspective-correct texture sampling.
use crate::EvalError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
    pub denominator: [f32; 3],
}

impl Matrix {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
        denominator: [0.0, 0.0, 1.0],
    };

    pub fn multiply(self, rhs: Self) -> Self {
        let [u, v, w] = rhs.denominator;
        Self {
            a: self.a * rhs.a + self.c * rhs.b + self.tx * u,
            b: self.b * rhs.a + self.d * rhs.b + self.ty * u,
            c: self.a * rhs.c + self.c * rhs.d + self.tx * v,
            d: self.b * rhs.c + self.d * rhs.d + self.ty * v,
            tx: self.a * rhs.tx + self.c * rhs.ty + self.tx * w,
            ty: self.b * rhs.tx + self.d * rhs.ty + self.ty * w,
            denominator: [
                self.dot(rhs.a, rhs.b, u),
                self.dot(rhs.c, rhs.d, v),
                self.dot(rhs.tx, rhs.ty, w),
            ],
        }
    }

    fn dot(self, x: f32, y: f32, z: f32) -> f32 {
        self.denominator[0] * x + self.denominator[1] * y + self.denominator[2] * z
    }
    pub fn weight(self, x: f32, y: f32) -> f32 {
        self.dot(x, y, 1.0)
    }
    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        let w = self.weight(x, y);
        (
            (self.a * x + self.c * y + self.tx) / w,
            (self.b * x + self.d * y + self.ty) / w,
        )
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Camera {
    eye: [f32; 3],
    focal: f32,
}
impl Camera {
    pub fn update(
        &mut self,
        position: Option<[f32; 3]>,
        focal: Option<f32>,
    ) -> Result<(), EvalError> {
        if let Some(eye) = position {
            self.eye = eye;
        }
        if let Some(focal) = focal {
            self.focal = focal;
        }
        if !self.focal.is_finite() || self.focal <= 0.0 {
            return Err(EvalError::DataError(
                "camera needs positive focal length".into(),
            ));
        }
        Ok(())
    }

    // libafp 0x10045dc0, 0x1000da10. At depth eye.z + focal the plane has unit scale.
    pub fn project(self, affine: Matrix, depth: [f32; 3]) -> Matrix {
        let [cx, cy, cz] = self.eye;
        let [u, v, w] = [
            depth[0] / self.focal,
            depth[1] / self.focal,
            (depth[2] - cz) / self.focal,
        ];
        Matrix {
            a: affine.a + cx * u,
            b: affine.b + cy * u,
            c: affine.c + cx * v,
            d: affine.d + cy * v,
            tx: affine.tx + cx * (w - 1.0),
            ty: affine.ty + cy * (w - 1.0),
            denominator: [u, v, w],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tilted_plane_preserves_vanishing_point_and_child_offset() {
        let mut camera = Camera::default();
        camera
            .update(Some([100.0, 50.0, -200.0]), Some(200.0))
            .unwrap();
        let plane = camera.project(Matrix::IDENTITY, [0.0, 1.0, 0.0]);
        assert_eq!(plane.apply(0.0, 0.0), (0.0, 0.0));
        assert_eq!(plane.apply(0.0, 200.0), (50.0, 125.0));
        assert_eq!(
            plane
                .multiply(Matrix {
                    ty: 200.0,
                    ..Matrix::IDENTITY
                })
                .apply(0.0, 0.0),
            (50.0, 125.0)
        );
    }
}
