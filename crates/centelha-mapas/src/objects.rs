//! Os objetos do desenho: a mesa, o caixote, o barril e os outros, com o tamanho de costume de cada um.
//!
//! O motor guarda só o contorno. Aqui o objeto novo nasce de um tipo, um meio e duas medidas: um retângulo, ou um octógono no
//! barril. O que veio de um arquivo com outro contorno se move, gira e se apaga igual, e só não muda de medida.

use std::collections::BTreeSet;

use centelha_grid::Point;
use centelha_grid::map::{OBJECT_HEIGHT_MAX, OBJECT_SPAN_MAX, Object, ObjectKind};

use crate::drawing::{Drawing, Part};
use crate::edit::Refusal;

/// O menor lado que o editor dá a um objeto, em cm.
pub const OBJECT_MIN: i32 = 10;

type Done<T = ()> = Result<T, Refusal>;

/// A largura, o comprimento e a altura de costume, em cm.
pub fn usual(kind: ObjectKind) -> (i32, i32, i32) {
    match kind {
        ObjectKind::Chair => (40, 40, 90),
        ObjectKind::Table => (160, 80, 80),
        ObjectKind::OakTable => (200, 100, 80),
        ObjectKind::Crate => (80, 60, 60),
        ObjectKind::BoundChest => (100, 60, 60),
        ObjectKind::Barrel => (60, 60, 90),
        ObjectKind::Shelf => (100, 40, 180),
        ObjectKind::Statue => (60, 60, 180),
    }
}

/// O contorno de costume do tipo na caixa de canto (`x`, `y`) e lados `w` e `h`.
fn shape(kind: ObjectKind, (x, y): (i32, i32), (w, h): (i32, i32)) -> Done<Vec<Point>> {
    let (right, low) = (x + w, y + h);
    let corners = if kind == ObjectKind::Barrel {
        // o canto cortado que deixa os oito lados quase iguais
        let c = w.min(h) * 29 / 100;
        vec![
            (x + c, y),
            (right - c, y),
            (right, y + c),
            (right, low - c),
            (right - c, low),
            (x + c, low),
            (x, low - c),
            (x, y + c),
        ]
    } else {
        vec![(x, y), (right, y), (right, low), (x, low)]
    };
    let points = corners.into_iter().map(|(x, y)| Point::new(x, y));
    points
        .collect::<Result<_, _>>()
        .map_err(|_| Refusal::OffMap)
}

/// A caixa do contorno: o canto e os lados.
fn frame(outline: &[Point]) -> Option<((i32, i32), (i32, i32))> {
    let side = |of: fn(Point) -> i32| {
        let all = outline.iter().map(|p| of(*p));
        Some((all.clone().min()?, all.max()?))
    };
    let ((x0, x1), (y0, y1)) = (side(Point::x)?, side(Point::y)?);
    Some(((x0, y0), (x1 - x0, y1 - y0)))
}

/// O meio do objeto.
pub fn middle(o: &Object) -> Option<Point> {
    let ((x, y), (w, h)) = frame(&o.outline)?;
    Point::new(x + w / 2, y + h / 2).ok()
}

/// A largura e o comprimento, se o contorno é o de costume do tipo; senão, nada.
pub fn size(o: &Object) -> Option<(i32, i32)> {
    let (corner, size) = frame(&o.outline)?;
    let all = |points: &[Point]| -> BTreeSet<Point> { points.iter().copied().collect() };
    let same = shape(o.kind, corner, size).is_ok_and(|s| all(&s) == all(&o.outline));
    same.then_some(size)
}

/// Um objeto do tipo, com as medidas de costume e o meio em `at`. `turned`: um quarto de volta. Perto da borda do mapa, ele
/// encosta nela.
///
/// # Errors
///
/// O mapa é menor que ele.
pub fn put(d: &mut Drawing, kind: ObjectKind, turned: bool, at: Point) -> Done<Part> {
    let (w, h, height) = usual(kind);
    let (w, h) = if turned { (h, w) } else { (w, h) };
    if w > d.width || h > d.height {
        return Err(Refusal::OffMap);
    }
    let corner = (
        (at.x() - w / 2).clamp(0, d.width - w),
        (at.y() - h / 2).clamp(0, d.height - h),
    );
    d.objects.push(Object {
        kind,
        outline: shape(kind, corner, (w, h))?,
        height,
        own_weight: None,
        own: None,
    });
    Ok(Part::Object(d.objects.len() - 1))
}

/// O objeto com outras medidas, no mesmo meio.
///
/// # Errors
///
/// Um lado fora de [`OBJECT_MIN`] a 10 m.
pub fn resized(o: &Object, (w, h): (i32, i32)) -> Done<Object> {
    let fits = |side| (OBJECT_MIN..=OBJECT_SPAN_MAX).contains(&side);
    if !fits(w) || !fits(h) {
        return Err(Refusal::ObjectSize);
    }
    let ((x, y), (was_w, was_h)) = frame(&o.outline).ok_or(Refusal::Missing)?;
    let corner = (x + was_w / 2 - w / 2, y + was_h / 2 - h / 2);
    Ok(Object {
        outline: shape(o.kind, corner, (w, h))?,
        ..o.clone()
    })
}

/// O objeto com outra altura.
///
/// # Errors
///
/// Fora de 1 cm a 10 m.
pub fn raised(o: &Object, height: i32) -> Done<Object> {
    if !(1..=OBJECT_HEIGHT_MAX).contains(&height) {
        return Err(Refusal::ObjectSize);
    }
    Ok(Object {
        height,
        ..o.clone()
    })
}

/// O objeto com outro tipo. A medida de costume vira a do tipo novo, no mesmo sentido; a que o Mestre escolheu fica. O peso, a
/// Absorção e a Vida voltam aos do tipo.
///
/// # Errors
///
/// O contorno novo passa da faixa do motor.
pub fn retyped(o: &Object, kind: ObjectKind) -> Done<Object> {
    let (was, new) = (usual(o.kind), usual(kind));
    let mut out = Object {
        kind,
        height: if o.height == was.2 { new.2 } else { o.height },
        own_weight: None,
        own: None,
        ..o.clone()
    };
    if let Some(now) = size(o) {
        let to = if now == (was.0, was.1) {
            (new.0, new.1)
        } else if now == (was.1, was.0) {
            (new.1, new.0)
        } else {
            now
        };
        out.outline = resized(&out, to)?.outline;
    }
    Ok(out)
}

/// Troca o objeto por outro.
///
/// # Errors
///
/// Ele não existe, ou o novo sairia do mapa.
pub fn set(d: &mut Drawing, at: usize, to: Object) -> Done {
    let on = |p: &Point| (0..=d.width).contains(&p.x()) && (0..=d.height).contains(&p.y());
    if !to.outline.iter().all(on) {
        return Err(Refusal::OffMap);
    }
    *d.objects.get_mut(at).ok_or(Refusal::Missing)? = to;
    Ok(())
}
