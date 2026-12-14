//! Read-only stick feedback on the existing controls pages. A sample is in
//! physical left/right order. Reapply the current settings when drawing so a
//! slider or role swap takes effect on the same frame.
use super::*;
use crate::gamepad::{StickSample, Sticks};
use glam::Vec2;

struct Reading {
    name: &'static str,
    role: &'static str,
    raw: Vec2,
    output: Vec2,
    zone: f32,
}

fn readings(sticks: Sticks, sample: StickSample) -> [Reading; 2] {
    let (move_name, look_name) = sticks.names();
    let (drive, look) = sticks.apply(sample.left, sample.right);
    let raw = |v: Vec2| {
        if v.length().is_finite() {
            v.clamp_length_max(1.)
        } else {
            Vec2::ZERO
        }
    };
    let (left, right) = (raw(sample.left), raw(sample.right));
    let (movement, aim) = if sticks.swapped {
        (right, left)
    } else {
        (left, right)
    };
    [
        Reading {
            name: move_name,
            role: "Move",
            raw: movement,
            output: drive,
            zone: sticks.steering_deadzone,
        },
        Reading {
            name: look_name,
            role: "Aim",
            raw: aim,
            output: look,
            zone: sticks.aim_deadzone,
        },
    ]
}

fn magnitude(v: Vec2) -> String {
    let value = v.length() * 100.;
    if value > 0. && value < 1. {
        "<1%".into()
    } else {
        format!("{value:.0}%")
    }
}

impl Reading {
    fn values(&self) -> String {
        format!(
            "Input {}    Output {}",
            magnitude(self.raw),
            magnitude(self.output)
        )
    }

    fn dial(&self, painter: &egui::Painter, center: Pos2, radius: f32) {
        let edge = Color32::from_rgb(123, 151, 153);
        let rim = egui::Stroke::new(1_f32, edge);
        painter.circle(center, radius, Color32::from_rgb(12, 24, 29), rim);
        for axis in [vec2(radius, 0.), vec2(0., radius)] {
            painter.line_segment(
                [center - axis, center + axis],
                egui::Stroke::new(1_f32, Color32::from_gray(65)),
            );
        }
        if self.zone > 0. {
            painter.circle(
                center,
                radius * self.zone.min(0.5),
                Color32::from_rgb(60, 73, 80),
                rim,
            );
        }
        let at = |v: Vec2| center + vec2(v.x, -v.y) * radius;
        painter.circle_stroke(
            at(self.raw),
            radius * 0.15,
            egui::Stroke::new(2_f32, ORANGE),
        );
        painter.circle_filled(at(self.output), radius * 0.085, MINT);
    }
}

/// Stay inside the spare space beside the settings column, including in a
/// split viewport. Never shrink or move the interactive sliders to fit.
pub(super) fn primary(p: &Panel<'_>, sticks: Sticks, sample: StickSample) {
    let size = p.ui.max_rect().size() / p.scale;
    let w = (size.x - 528.).min(425.);
    if w < 340. || size.y < 476. {
        return;
    }
    let x = 490. + (size.x - 490. - w) / 2.;
    let y = (size.y - 418.) / 2.;
    let painter = p.ui.painter();
    painter.rect_filled(p.rect(x, y, w, 418.), 5., INK);
    painter.rect_filled(p.rect(x, y, w, 5.), 0., ORANGE);
    let line = |dx, dy, size, label: &str, color, bold| {
        p.text_mid_in(
            (x + dx, y + dy, Some(w - dx - 18.)),
            size,
            label,
            color,
            bold,
        );
    };
    line(20., 35., 29., "STICK CHECK", PAPER, true);
    line(
        20.,
        69.,
        17.,
        "Release both sticks to check for drift.",
        PAPER,
        false,
    );
    for (i, read) in readings(sticks, sample).iter().enumerate() {
        let top = 94. + 126. * i as f32;
        painter.rect_filled(
            p.rect(x + 20., y + top, w - 40., 1.),
            0.,
            Color32::from_gray(71),
        );
        read.dial(painter, p.xy(x + 68., y + top + 63.), 43. * p.scale);
        let title = format!("{}  ·  {}", read.name, read.role);
        let zone = format!("Deadzone {:.0}%", read.zone * 100.);
        let values = read.values();
        line(131., top + 29., 22., &title, MINT, true);
        line(131., top + 64., 16., &values, PAPER, false);
        line(131., top + 96., 16., &zone, PAPER, false);
        p.accessible_label(
            p.rect(x + 15., y + top, w - 30., 123.),
            p.ui.id().with(("stick check", i)),
            &format!("{title}. {values}. {zone}"),
        );
    }
    line(
        20.,
        364.,
        16.,
        "If Output stays above 0% at rest,",
        PAPER,
        false,
    );
    line(20., 393., 16., "raise that stick’s deadzone.", PAPER, false);
}

pub(super) fn guest(ui: &mut Ui, scale: f32, sticks: Sticks, sample: StickSample, aim: bool) {
    let read = &readings(sticks, sample)[usize::from(aim)];
    widgets::paragraph(
        ui,
        scale,
        &format!("{} · {}", read.name, read.values()),
        PAPER,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuning_follows_the_physical_stick_when_roles_change() {
        let sample = StickSample {
            left: Vec2::X * 0.15,
            right: Vec2::Y * 0.6,
        };
        let mut sticks = Sticks::default();
        let [movement, aim] = readings(sticks, sample);
        assert_eq!(movement.name, "Left stick");
        assert_eq!(movement.values(), "Input 15%    Output 0%");
        assert_eq!(aim.name, "Right stick");
        assert_eq!(aim.raw.y, 0.6);
        assert!(aim.output.y > 0.);
        sticks.swapped = true;
        sticks.aim_deadzone = 0.1;
        let [movement, aim] = readings(sticks, sample);
        assert_eq!(movement.name, "Right stick");
        assert_eq!(movement.output, sticks.apply(sample.left, sample.right).0);
        assert_eq!(aim.raw, sample.left);
        assert!(aim.output.x > 0.);
        assert_eq!(aim.name, "Left stick");
        assert_eq!(magnitude(Vec2::X * 0.0002), "<1%");
    }
}
