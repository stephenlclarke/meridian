//! Line-oriented worker used by the fleet measurement drivers. Numeric fields
//! are decimal integers or exact fractions, never floating-point JSON numbers.
mod contact;
mod directed;
mod inputs;
mod mesh;
mod onager;
mod original;
mod surface;
use mesh::{Index, Point, Triangle};
use num_bigint::BigInt as Z;
use num_rational::BigRational as Q;
use std::io::{self, BufRead, Write};
use std::str::{FromStr, SplitAsciiWhitespace};

type ResultOf<T> = Result<T, &'static str>;
struct Input<'a>(SplitAsciiWhitespace<'a>);
impl Input<'_> {
    fn read<T: FromStr>(&mut self) -> ResultOf<T> {
        self.0
            .next()
            .ok_or("missing field")?
            .parse()
            .map_err(|_| "invalid number")
    }
    fn triple<T: FromStr>(&mut self) -> ResultOf<[T; 3]> {
        Ok([self.read()?, self.read()?, self.read()?])
    }
    fn face<T: FromStr>(&mut self) -> ResultOf<[[T; 3]; 3]> {
        Ok([self.triple()?, self.triple()?, self.triple()?])
    }
    fn list<T>(&mut self, mut parse: impl FnMut(&mut Self) -> ResultOf<T>) -> ResultOf<Vec<T>> {
        let count = self.read::<usize>()?;
        if count > 1_000_000 {
            return Err("too many entries");
        }
        (0..count).map(|_| parse(self)).collect()
    }
    fn rational_points(&mut self) -> ResultOf<Vec<contact::Point>> {
        self.list(Self::triple)
    }
    fn contacts(&mut self, command: &str) -> ResultOf<String> {
        match command {
            "bounds" => {
                let [lo, hi] = contact::bounds(&self.rational_points()?)?;
                Ok(format!("{} {}", join(lo), join(hi)))
            }
            "planes" => {
                let units: Z = self.read()?;
                let source = self.rational_points()?;
                let pieces = self.list(|input| Ok((input.triple()?, input.rational_points()?)))?;
                let scale = contact::scale(source.iter().chain(pieces.iter().flat_map(|(_, p)| p)));
                let convert = |points: &[contact::Point]| {
                    points
                        .iter()
                        .map(|q| contact::integer(q, &scale))
                        .collect::<Vec<_>>()
                };
                let obstacle = convert(&source);
                let gaps = pieces
                    .iter()
                    .map(|(axis, p)| {
                        contact::clearance(&convert(p), &obstacle, axis, &(&units * &scale))
                    })
                    .collect::<ResultOf<Vec<_>>>()?;
                Ok(gaps.into_iter().min().ok_or("no pieces")?.to_string())
            }
            "tetra" => {
                let pts = [
                    self.triple()?,
                    self.triple()?,
                    self.triple()?,
                    self.triple()?,
                    self.triple()?,
                ];
                let scale = contact::scale(pts.iter());
                Ok(u8::from(contact::tetra(
                    pts.each_ref().map(|p| contact::integer(p, &scale)),
                ))
                .to_string())
            }
            "weights" => {
                let tri: [[Q; 2]; 3] = [
                    [self.read()?, self.read()?],
                    [self.read()?, self.read()?],
                    [self.read()?, self.read()?],
                ];
                let w = contact::weights(
                    tri.each_ref().map(|p| [&p[0], &p[1]]),
                    &self.read()?,
                    &self.read()?,
                );
                Ok(w.map(join).unwrap_or_default())
            }
            "inside" => {
                let point = self.triple()?;
                let triangles = self.list(Self::face)?;
                let scale =
                    contact::scale(std::iter::once(&point).chain(triangles.iter().flatten()));
                let faces = triangles
                    .iter()
                    .map(|face| face.each_ref().map(|p| contact::integer(p, &scale)))
                    .collect::<Vec<_>>();
                Ok(join(contact::inside(
                    &contact::integer(&point, &scale),
                    &faces,
                )?))
            }
            "station" => {
                let pieces = self.list(|i| contact::bounds(&i.rational_points()?))?;
                let boxes = self.list(|i| Ok([i.triple()?, i.triple()?]))?;
                Ok(
                    contact::station(&pieces, &boxes, self.read()?, [self.read()?, self.read()?])?
                        .to_string(),
                )
            }
            "lip" => {
                let (t, p, w) = contact::lip(
                    &self.face()?,
                    &self.triple()?,
                    self.read()?,
                    [self.read()?, self.read()?],
                )?;
                Ok(format!("{t} {} {}", join(p), join(w)))
            }
            _ => Err("unknown operation"),
        }
    }
}

fn join<T: ToString>(values: impl IntoIterator<Item = T>) -> String {
    values
        .into_iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

fn request(line: &str, indices: &mut Vec<Index>) -> ResultOf<String> {
    let mut input = Input(line.split_ascii_whitespace());
    let operation = input.0.next().ok_or("missing operation")?;
    let output = match operation {
        "project" => {
            let a: [Q; 3] = input.triple()?;
            let b: [Q; 3] = input.triple()?;
            a.into_iter()
                .zip(b)
                .map(|(x, y)| x * y)
                .sum::<Q>()
                .to_string()
        }
        "report" => inputs::report(&mut input)?,
        "fan-bits" => inputs::fan(&mut input)?,
        "adaptive-bits" => {
            let index = indices.get(input.read::<usize>()?).ok_or("unknown mesh")?;
            inputs::adaptive(index, &mut input)?
        }
        "mesh" | "grid" => {
            let faces = if operation == "grid" {
                inputs::triangles(&mut input)?
            } else {
                input.list(Input::face)?
            };
            let index = Index::new(faces)?;
            if input.0.next().is_some() {
                return Err("unexpected fields");
            }
            let id = indices.len();
            indices.push(index);
            id.to_string()
        }
        "lower" => {
            let point = input.triple()?;
            let scale = input.read()?;
            let mm = input.read()?;
            surface::verify_lower(&point, scale, mm, &input.list(Input::face)?)?;
            String::new()
        }
        "distance" => {
            let d = mesh::distance(&input.triple()?, &input.face()?);
            format!("{} {}", d.0, d.1)
        }
        "nearest" | "upper" | "upper-bits" => {
            let index = indices.get(input.read::<usize>()?).ok_or("unknown mesh")?;
            if operation == "nearest" {
                let h = index.nearest(&input.triple()?);
                format!("{} {} {}", h.distance.0, h.distance.1, join(h.faces))
            } else {
                let target = input.read()?;
                let triangles = if operation == "upper-bits" {
                    inputs::triangles(&mut input)?
                } else {
                    input.list(Input::face)?
                };
                surface::full_upper(index, triangles, target).to_string()
            }
        }
        "directed" => {
            let index = indices.get(input.read::<usize>()?).ok_or("unknown mesh")?;
            let scale = input.read()?;
            let (w, upper, refined) = directed::measure(index, input.list(Input::face)?, scale)?;
            format!(
                "{} {upper} {refined} {} {} {}",
                w.best,
                w.face,
                join(w.point),
                join(w.ties)
            )
        }
        "adaptive" => {
            let index = indices.get(input.read::<usize>()?).ok_or("unknown mesh")?;
            let target = input.read()?;
            let samples = input.list(Input::triple)?;
            let refined = surface::threshold(index, samples, target)?;
            surface::full_upper(index, input.list(Input::face)?, refined).to_string()
        }
        "fan" => {
            let scale: Z = input.read()?;
            let points: Vec<Point> = input.list(Input::triple)?;
            surface::certify(&points, scale, &input.list(Input::triple)?)?;
            String::new()
        }
        _ => input.contacts(operation)?,
    };
    if input.0.next().is_some() {
        return Err("unexpected fields");
    }
    Ok(output)
}
fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--air") {
        return onager::audit::air::run(&std::env::args().skip(2).collect::<Vec<_>>())
            .map_err(|e| io::Error::other(e.to_string()));
    }
    if std::env::args().nth(1).as_deref() == Some("--audit") {
        return onager::audit::run(&std::env::args().skip(2).collect::<Vec<_>>())
            .map_err(|e| io::Error::other(e.to_string()));
    }
    if std::env::args().nth(1).as_deref() == Some("--onager") {
        return onager::verify().map_err(|e| io::Error::other(e.to_string()));
    }
    if std::env::args().nth(1).as_deref() == Some("--original") {
        return original::run(&std::env::args().skip(2).collect::<Vec<_>>())
            .map_err(|e| io::Error::other(e.to_string()));
    }
    serve(io::stdin().lock(), io::stdout().lock())
}

fn serve(input: impl BufRead, mut stdout: impl Write) -> io::Result<()> {
    let mut indices = Vec::new();
    for line in input.lines() {
        match request(&line?, &mut indices) {
            Ok(value) => writeln!(stdout, "ok {value}")?,
            Err(message) => writeln!(stdout, "error {message}")?,
        }
        stdout.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
