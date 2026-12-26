use std::collections::{HashMap, HashSet};

use glam::{EulerRot, Quat, Vec3, Vec4};

use crate::{ObjectId, Scene};

/// Keys cannot make a [`Curve`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CurveError {
    /// There are no keys.
    #[error("a curve needs at least one key")]
    Empty,
    /// A time or value is NaN or infinite.
    #[error("key {0} is not finite")]
    NotFinite(usize),
    /// A key is earlier than the one before it.
    #[error("key {0} is earlier than the one before it")]
    Order(usize),
}

mod sealed {
    use glam::{Quat, Vec3, Vec4};

    pub trait Value: Copy {
        fn to_vec4(self) -> Vec4;
        fn from_vec4(v: Vec4) -> Self;
        /// Goes from `a` at 0 to `b` at 1.
        fn mix(a: Self, b: Self, t: f32) -> Self;
        /// The way to write `self` that is closest to `other`.
        fn near(self, _other: Self) -> Self {
            self
        }
    }

    impl Value for Vec3 {
        fn to_vec4(self) -> Vec4 {
            self.extend(0.0)
        }
        fn from_vec4(v: Vec4) -> Self {
            v.truncate()
        }
        fn mix(a: Self, b: Self, t: f32) -> Self {
            a.lerp(b, t)
        }
    }

    impl Value for Quat {
        fn to_vec4(self) -> Vec4 {
            self.into()
        }
        fn from_vec4(v: Vec4) -> Self {
            Self::from_vec4(v.try_normalize().unwrap_or(Vec4::W))
        }
        fn mix(a: Self, b: Self, t: f32) -> Self {
            a.slerp(b, t)
        }
        fn near(self, other: Self) -> Self {
            // A rotation and its negation are the same.
            if self.dot(other) < 0.0 { -self } else { self }
        }
    }
}

/// What a [`Curve`] can go through: `Vec3` and `Quat`.
pub trait CurveValue: sealed::Value {}
impl<T: sealed::Value> CurveValue for T {}

#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Step,
    Linear,
    /// Rates of change on arrival at and departure from each key.
    Cubic(Vec<[Vec4; 2]>),
}

/// A value that changes over time, given by keys: times in seconds, and values.
///
/// Before the first key it has the first value, after the last key the last.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve<T> {
    times: Vec<f32>,
    values: Vec<T>,
    shape: Shape,
}

impl<T: CurveValue> Curve<T> {
    /// Goes straight from key to key. Rotations take the shortest way, so keys
    /// must be less than half a turn apart; see [`Channel::Angles`] for more.
    ///
    /// # Errors
    ///
    /// Fails if there are no keys, they are not in order of time, or not finite.
    pub fn linear(keys: impl IntoIterator<Item = (f32, T)>) -> Result<Self, CurveError> {
        let (times, values) = keys.into_iter().unzip();
        Self::new(times, values, Shape::Linear)
    }

    /// Jumps to each value when its time comes.
    ///
    /// # Errors
    ///
    /// See [`linear`](Self::linear).
    pub fn step(keys: impl IntoIterator<Item = (f32, T)>) -> Result<Self, CurveError> {
        let (times, values) = keys.into_iter().unzip();
        Self::new(times, values, Shape::Step)
    }

    /// Goes smoothly through the keys, never beyond them. Starts and stops gently,
    /// unless it ends where it began: then it can repeat without a hitch.
    ///
    /// # Errors
    ///
    /// See [`linear`](Self::linear).
    pub fn smooth(keys: impl IntoIterator<Item = (f32, T)>) -> Result<Self, CurveError> {
        let (times, values) = keys.into_iter().unzip();
        let mut curve = Self::new(times, values, Shape::Linear)?;
        for i in 1..curve.values.len() {
            curve.values[i] = curve.values[i].near(curve.values[i - 1]);
        }
        let points: Vec<Vec4> = curve.values.iter().map(|v| v.to_vec4()).collect();
        let steps: Vec<(f32, Vec4)> = (1..points.len())
            .map(|i| (curve.times[i] - curve.times[i - 1], points[i] - points[i - 1]))
            .collect();
        let mut rates = vec![Vec4::ZERO; points.len()];
        for (rate, pair) in rates.iter_mut().skip(1).zip(steps.windows(2)) {
            *rate = gentle_rate(pair[0], pair[1]);
        }
        if let (Some(&first), Some(&last)) = (steps.first(), steps.last())
            && points[0] == points[points.len() - 1]
        {
            let rate = gentle_rate(last, first);
            rates[0] = rate;
            rates[points.len() - 1] = rate;
        }
        curve.shape = Shape::Cubic(rates.into_iter().map(|rate| [rate, rate]).collect());
        Ok(curve)
    }

    /// A cubic spline. Each key has a rate of change per second on arrival, a value,
    /// and a rate on departure, as in glTF.
    ///
    /// # Errors
    ///
    /// See [`linear`](Self::linear).
    pub fn cubic(keys: impl IntoIterator<Item = (f32, Vec4, T, Vec4)>) -> Result<Self, CurveError> {
        let (mut times, mut values, mut rates) = (Vec::new(), Vec::new(), Vec::new());
        for (time, arrival, value, departure) in keys {
            times.push(time);
            values.push(value);
            rates.push([arrival, departure]);
        }
        if let Some(i) = rates.iter().position(|[a, b]| !a.is_finite() || !b.is_finite()) {
            return Err(CurveError::NotFinite(i));
        }
        Self::new(times, values, Shape::Cubic(rates))
    }

    fn new(times: Vec<f32>, values: Vec<T>, shape: Shape) -> Result<Self, CurveError> {
        if times.is_empty() {
            return Err(CurveError::Empty);
        }
        let finite = |(time, value): (&f32, &T)| time.is_finite() && value.to_vec4().is_finite();
        if let Some(i) = times.iter().zip(&values).position(|key| !finite(key)) {
            return Err(CurveError::NotFinite(i));
        }
        if let Some(i) = times.windows(2).position(|pair| pair[1] < pair[0]) {
            return Err(CurveError::Order(i + 1));
        }
        Ok(Self { times, values, shape })
    }

    /// The value at a time.
    pub fn at(&self, time: f32) -> T {
        let next = self.times.partition_point(|&key| key <= time);
        if next == 0 {
            return self.values[0];
        }
        let last = next - 1;
        if next == self.times.len() {
            return self.values[last];
        }
        let (a, b) = (self.values[last], self.values[next]);
        let length = self.times[next] - self.times[last];
        let s = (time - self.times[last]) / length;
        match &self.shape {
            Shape::Step => a,
            Shape::Linear => T::mix(a, b, s),
            Shape::Cubic(rates) => {
                let (s2, s3) = (s * s, s * s * s);
                T::from_vec4(
                    a.to_vec4() * (2.0 * s3 - 3.0 * s2 + 1.0)
                        + rates[last][1] * (length * (s3 - 2.0 * s2 + s))
                        + b.to_vec4() * (3.0 * s2 - 2.0 * s3)
                        + rates[next][0] * (length * (s3 - s2)),
                )
            }
        }
    }

    /// The time of the last key.
    pub fn end(&self) -> f32 {
        self.times[self.times.len() - 1]
    }
}

/// The rate of change at a key between two steps that keeps a cubic from going
/// beyond the keys (Fritsch and Butland, 1984). Steps are a duration and a change.
fn gentle_rate((before, from): (f32, Vec4), (after, to): (f32, Vec4)) -> Vec4 {
    if before <= 0.0 || after <= 0.0 {
        return Vec4::ZERO;
    }
    let (from, to) = (from / before, to / after);
    let (w1, w2) = (2.0 * after + before, after + 2.0 * before);
    Vec4::from_array(std::array::from_fn(|i| {
        // Turning points are level.
        if from[i] * to[i] <= 0.0 { 0.0 } else { (w1 + w2) / (w1 / from[i] + w2 / to[i]) }
    }))
}

/// Which part of an object's transform changes, and how.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Channel {
    /// Position relative to the parent.
    Position(Curve<Vec3>),
    /// Rotation.
    Rotation(Curve<Quat>),
    /// Rotation as XYZ Euler angles in degrees. Unlike [`Rotation`](Self::Rotation),
    /// this can make whole turns: from 0 to 360.
    Angles(Curve<Vec3>),
    /// Per-axis scale.
    Scale(Curve<Vec3>),
}

impl Channel {
    /// The time of the last key.
    pub fn end(&self) -> f32 {
        match self {
            Self::Position(curve) | Self::Angles(curve) | Self::Scale(curve) => curve.end(),
            Self::Rotation(curve) => curve.end(),
        }
    }
}

/// One moving property of one object.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// What moves. Nothing happens if it has been removed from the scene.
    pub object: ObjectId,
    /// How it moves.
    pub channel: Channel,
}

/// Movements that belong together, such as the walk of a character.
///
/// Add it to [`Scene::animations`], then call [`Scene::animate`] for every frame.
///
/// ```
/// use rust3d_core::{math::Vec3, *};
///
/// let mut scene = Scene::new();
/// let cube = scene.add(Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), StandardMaterial::new()));
///
/// // Up and down, and around once, every two seconds.
/// let up_and_down = [(0.0, Vec3::ZERO), (1.0, Vec3::Y), (2.0, Vec3::ZERO)];
/// let around = [(0.0, Vec3::ZERO), (2.0, Vec3::Y * 360.0)];
/// scene.animations.push(
///     Animation::new("dance")
///         .with(cube, Channel::Position(Curve::smooth(up_and_down)?))
///         .with(cube, Channel::Angles(Curve::linear(around)?)),
/// );
///
/// scene.animate(1.0);
/// assert_eq!(scene[cube].transform.position, Vec3::Y);
/// # Ok::<(), CurveError>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    /// Name for people and [`Scene::play`]. Need not be unique; may be empty.
    pub name: String,
    /// What moves.
    pub tracks: Vec<Track>,
    /// How much this counts where animations move the same object: they are averaged.
    /// 0 means that it is not playing.
    pub weight: f32,
    /// When it starts, in the time given to [`Scene::animate`].
    pub start: f32,
    /// Whether it starts again when it ends, rather than stay as it is then.
    pub repeat: bool,
}

impl Animation {
    /// An animation without movements, which plays from time 0 and repeats.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), tracks: Vec::new(), weight: 1.0, start: 0.0, repeat: true }
    }

    /// Adds a movement.
    #[must_use]
    pub fn with(mut self, object: ObjectId, channel: Channel) -> Self {
        self.tracks.push(Track { object, channel });
        self
    }

    /// Sets when it starts, in seconds.
    #[must_use]
    pub fn start(mut self, start: f32) -> Self {
        self.start = start;
        self
    }

    /// Sets whether it starts again when it ends.
    #[must_use]
    pub fn repeat(mut self, repeat: bool) -> Self {
        self.repeat = repeat;
        self
    }

    /// Length in seconds: the time of the last key.
    pub fn duration(&self) -> f32 {
        self.tracks.iter().map(|track| track.channel.end()).fold(0.0, f32::max)
    }

    /// How far into the animation a time is.
    fn local_time(&self, time: f32) -> f32 {
        let (time, duration) = (time - self.start, self.duration());
        if self.repeat && duration > 0.0 { time.rem_euclid(duration) } else { time }
    }
}

/// A weighted average that grows as values are added.
struct Average<T> {
    value: Option<T>,
    weight: f32,
}

impl<T> Default for Average<T> {
    fn default() -> Self {
        Self { value: None, weight: 0.0 }
    }
}

impl<T: CurveValue> Average<T> {
    fn add(&mut self, value: T, weight: f32) {
        self.weight += weight;
        let mixed = self.value.map(|old| T::mix(old, value, weight / self.weight));
        self.value = Some(mixed.unwrap_or(value));
    }
}

#[derive(Default)]
struct Pose {
    position: Average<Vec3>,
    rotation: Average<Quat>,
    scale: Average<Vec3>,
}

impl Scene {
    /// Moves every object to where the playing [`animations`](Self::animations) have it
    /// at a time in seconds. Only that time matters, not what was shown before, so
    /// the same time always gives the same picture.
    ///
    /// Properties that no animation changes stay as they are.
    pub fn animate(&mut self, time: f32) {
        let mut poses: HashMap<ObjectId, Pose> = HashMap::new();
        for animation in self.animations.iter().filter(|a| a.weight > 0.0) {
            let (time, weight) = (animation.local_time(time), animation.weight);
            for Track { object, channel } in &animation.tracks {
                let pose = poses.entry(*object).or_default();
                match channel {
                    Channel::Position(curve) => pose.position.add(curve.at(time), weight),
                    Channel::Rotation(curve) => pose.rotation.add(curve.at(time), weight),
                    Channel::Angles(curve) => {
                        let [x, y, z] = curve.at(time).to_array().map(f32::to_radians);
                        pose.rotation.add(Quat::from_euler(EulerRot::XYZ, x, y, z), weight);
                    }
                    Channel::Scale(curve) => pose.scale.add(curve.at(time), weight),
                }
            }
        }
        for (id, pose) in poses {
            let Some(object) = self.get_mut(id) else { continue };
            let transform = &mut object.transform;
            transform.position = pose.position.value.unwrap_or(transform.position);
            transform.rotation = pose.rotation.value.unwrap_or(transform.rotation);
            transform.scale = pose.scale.value.unwrap_or(transform.scale);
        }
    }

    /// Plays the first animation with this name instead of all others that move the
    /// same objects, and returns it, for example to set its [`start`](Animation::start).
    /// `None` if there is none.
    ///
    /// To go from one to another gradually, change their
    /// [`weight`](Animation::weight) over time instead.
    pub fn play(&mut self, name: &str) -> Option<&mut Animation> {
        let index = self.animations.iter().position(|a| a.name == name)?;
        let moved: HashSet<_> = self.animations[index].tracks.iter().map(|t| t.object).collect();
        for other in &mut self.animations {
            if other.tracks.iter().any(|track| moved.contains(&track.object)) {
                other.weight = 0.0;
            }
        }
        let animation = &mut self.animations[index];
        animation.weight = 1.0;
        Some(animation)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests should fail loudly")]
mod tests {
    use super::*;
    use crate::{IntoObject, Object3D};

    fn x(value: f32) -> Vec3 {
        Vec3::X * value
    }

    fn slide(object: ObjectId, name: &str, to: f32) -> Animation {
        let curve = Curve::linear([(0.0, Vec3::ZERO), (2.0, x(to))]).unwrap();
        Animation::new(name).with(object, Channel::Position(curve))
    }

    #[test]
    fn curves_go_through_their_keys_and_stop_at_the_ends() {
        let keys = [(1.0, x(0.0)), (2.0, x(4.0)), (4.0, x(6.0))];
        let curves = [Curve::linear(keys), Curve::step(keys), Curve::smooth(keys)];
        for curve in curves.map(Result::unwrap) {
            for (time, value) in keys {
                assert_eq!(curve.at(time), value);
            }
            assert_eq!((curve.at(-9.0), curve.at(9.0)), (x(0.0), x(6.0)));
            assert_eq!(curve.at(f32::NAN), x(0.0));
        }
        assert_eq!(Curve::linear(keys).unwrap().at(1.25), x(1.0));
        assert_eq!(Curve::step(keys).unwrap().at(1.99), x(0.0));
    }

    #[test]
    fn cubic_curves_follow_their_rates() {
        // x = t² has the rate 2t, and is a cubic, so it must come out exactly.
        let key = |t: f32| (t, Vec4::X * 2.0 * t, x(t * t), Vec4::X * 2.0 * t);
        let curve = Curve::cubic([key(0.0), key(1.0), key(3.0)]).unwrap();
        for t in [0.25, 0.5, 1.5, 2.9] {
            assert!((curve.at(t).x - t * t).abs() < 1e-5, "{t}: {}", curve.at(t));
        }
    }

    #[test]
    fn smooth_curves_never_overshoot_and_repeat_without_a_hitch() {
        let still =
            Curve::smooth([(0.0, 0.0), (1.0, 0.0), (2.0, 5.0), (3.0, 5.0)].map(|(t, v)| (t, x(v))));
        let still = still.unwrap();
        for i in 0..=300 {
            let value = still.at(i as f32 / 100.0).x;
            assert!((0.0..=5.0).contains(&value), "{i}: {value}");
        }
        // Ends where it began, on its way up.
        let wave = [(0.0, 0.0), (1.0, 1.0), (3.0, -1.0), (4.0, 0.0)].map(|(t, v)| (t, x(v)));
        let wave = Curve::smooth(wave).unwrap();
        let (start, end) = (wave.at(0.01).x / 0.01, -wave.at(3.99).x / 0.01);
        assert!(start > 0.5 && (start - end).abs() < 0.05, "{start} {end}");
    }

    #[test]
    fn rotations_take_the_shortest_way() {
        let (from, to) = (Quat::from_rotation_y(0.0), -Quat::from_rotation_y(1.0));
        for curve in
            [Curve::linear([(0.0, from), (1.0, to)]), Curve::smooth([(0.0, from), (1.0, to)])]
        {
            let half = curve.unwrap().at(0.5);
            assert!(half.is_normalized());
            assert!(half.angle_between(Quat::from_rotation_y(0.5)) < 1e-3, "{half}");
        }
    }

    #[test]
    fn unusable_keys_are_refused() {
        assert_eq!(Curve::<Vec3>::linear([]), Err(CurveError::Empty));
        assert_eq!(Curve::step([(0.0, x(f32::NAN))]), Err(CurveError::NotFinite(0)));
        assert_eq!(Curve::smooth([(1.0, x(0.0)), (0.0, x(0.0))]), Err(CurveError::Order(1)));
        // Two keys at once are a jump.
        let jump =
            Curve::smooth([(0.0, x(0.0)), (1.0, x(1.0)), (1.0, x(5.0)), (2.0, x(6.0))]).unwrap();
        assert_eq!(jump.at(1.0), x(5.0));
        assert!(jump.at(0.99).x <= 1.0);
    }

    #[test]
    fn angles_can_make_whole_turns() {
        let mut scene = Scene::new();
        let wheel = scene.add(Object3D::group());
        let turn = Curve::linear([(0.0, Vec3::ZERO), (4.0, Vec3::Z * 360.0)]).unwrap();
        scene.animations.push(Animation::new("").with(wheel, Channel::Angles(turn)));
        for (time, expected) in
            [(1.0, Vec3::Y), (2.0, Vec3::NEG_X), (3.0, Vec3::NEG_Y), (5.0, Vec3::Y)]
        {
            scene.animate(time);
            let spoke = scene[wheel].transform.rotation * Vec3::X;
            assert!(spoke.abs_diff_eq(expected, 1e-5), "{time}: {spoke}");
        }
    }

    #[test]
    fn animations_repeat_start_later_or_stop() {
        let mut scene = Scene::new();
        let object = scene.add(Object3D::group().at(0.0, 7.0, 0.0).scaled(2.0, 2.0, 2.0));
        scene.animations.push(slide(object, "", 2.0));
        let mut position = |time, change: fn(&mut Animation)| {
            change(&mut scene.animations[0]);
            scene.animate(time);
            // What is not animated stays.
            assert_eq!(scene[object].transform.scale, Vec3::splat(2.0));
            scene[object].transform.position.x
        };
        assert_eq!(position(0.5, |_| {}), 0.5);
        assert_eq!(position(5.0, |_| {}), 1.0);
        assert_eq!(position(-0.5, |_| {}), 1.5);
        assert_eq!(position(1.5, |a| a.start = 1.0), 0.5);
        assert_eq!(position(9.0, |a| a.repeat = false), 2.0);
        assert_eq!(position(0.0, |_| {}), 0.0);
    }

    #[test]
    fn animations_of_the_same_object_are_averaged() {
        let mut scene = Scene::new();
        let object = scene.add(Object3D::group());
        let other = scene.add(Object3D::group());
        scene.animations =
            vec![slide(object, "walk", 2.0), slide(object, "run", 6.0), slide(other, "wave", 1.0)];
        scene.animations[0].weight = 3.0;
        scene.animate(1.0);
        // (3 · 1 + 1 · 3) / 4
        assert!((scene[object].transform.position.x - 1.5).abs() < 1e-6);

        scene.play("run").unwrap().start = 0.5;
        scene.animate(1.0);
        assert_eq!(scene[object].transform.position.x, 1.5);
        assert_eq!(scene.animations.iter().map(|a| a.weight).collect::<Vec<_>>(), [0.0, 1.0, 1.0]);
        assert!(scene.play("swim").is_none());
    }

    #[test]
    fn copies_of_a_scene_move_by_themselves() {
        let mut model = Scene::new();
        let wheel = model.add(Object3D::group().named("wheel"));
        let gone = model.add(Object3D::group());
        model.animations.push(slide(wheel, "roll", 2.0));
        model.animations.push(slide(gone, "vanish", 2.0));
        model.remove(gone);

        let mut scene = Scene::new();
        let copies = [scene.add_scene(&model), scene.add_scene(&model)];
        scene.animations[2].start = 1.0;
        scene.animate(1.5);
        let positions = copies.map(|c| scene[scene.children(c)[0]].transform.position.x);
        assert_eq!(positions, [1.5, 0.5]);
        // Removed objects are no problem, neither before nor after copying.
        scene.remove(copies[0]);
        scene.animate(0.0);
        model.animate(0.0);
    }
}
