//! Icons use a 24 × 24 coordinate system.

use super::paint::*;

#[derive(Clone, Copy)]
pub enum Icon {
    Pulse,
    Timer,
    Files,
    Folder,
    Right,
    Left,
    Play,
    Stop,
    Check,
    Cross,
    Lock,
    Clock,
    Computer,
    Router,
    Globe,
    File,
    Example,
    Down,
}

impl Canvas {
    pub fn logo(&mut self, x: f32, y: f32, s: f32) {
        self.rect([x, y, s, s], s * 0.28, TEAL);
        self.icon(Icon::Pulse, x + s / 2., y + s / 2., s * 0.78, WHITE);
    }

    pub fn icon(&mut self, kind: Icon, x: f32, y: f32, size: f32, c: u32) {
        let u = size / 24.;
        let (l, t) = (x - 12. * u, y - 12. * u);
        let w = if size > 32. { 1.45 * u } else { 1.85 * u };
        let draw = |this: &mut Self, pts: &[(f32, f32)]| {
            let p: Vec<_> = pts.iter().map(|(a, b)| (l + u * a, t + u * b)).collect();
            this.line(&p, w, c);
        };
        let frame = |this: &mut Self, a: f32, b: f32, dx: f32, dy: f32, r: f32| {
            this.outline([l + a * u, t + b * u, dx * u, dy * u], r * u, w, c)
        };
        let pt =
            |this: &mut Self, a: f32, b: f32, r: f32| this.disc(l + a * u, t + b * u, r * u, c);
        let arc = |this: &mut Self, cx: f32, cy: f32, rx: f32, ry: f32, a: f32, b: f32| {
            let p: Vec<_> = (0..=48)
                .map(|i| {
                    let z = (a + (b - a) * i as f32 / 48.).to_radians();
                    (cx + rx * z.cos(), cy + ry * z.sin())
                })
                .collect();
            draw(this, &p)
        };
        match kind {
            Icon::Pulse => draw(
                self,
                &[
                    (1.5, 12.),
                    (6., 12.),
                    (9.5, 3.),
                    (14., 21.),
                    (17.5, 12.),
                    (22.5, 12.),
                ],
            ),
            Icon::Timer => {
                arc(self, 12., 13.5, 8.3, 8.3, 0., 360.);
                draw(self, &[(10., 2.), (14., 2.)]);
                draw(self, &[(12., 13.5), (15.5, 10.)]);
                draw(self, &[(18., 7.5), (20., 5.5)])
            }
            Icon::Files => {
                frame(self, 7., 2.5, 13., 16., 1.8);
                draw(self, &[(4., 6.), (4., 21.5), (16., 21.5)]);
                draw(self, &[(10., 8.), (17., 8.)]);
                draw(self, &[(10., 12.), (15., 12.)]);
            }
            Icon::Folder => {
                draw(
                    self,
                    &[
                        (2., 6.),
                        (2., 20.),
                        (22., 20.),
                        (22., 7.),
                        (12., 7.),
                        (9., 4.),
                        (2., 4.),
                        (2., 6.),
                    ],
                );
                draw(self, &[(2., 10.), (22., 10.)])
            }
            Icon::File => {
                draw(
                    self,
                    &[
                        (5., 2.),
                        (14., 2.),
                        (20., 8.),
                        (20., 22.),
                        (5., 22.),
                        (5., 2.),
                    ],
                );
                draw(self, &[(14., 2.), (14., 8.), (20., 8.)]);
                draw(self, &[(9., 13.), (16., 13.)]);
                draw(self, &[(9., 17.), (14., 17.)]);
            }
            Icon::Right => draw(self, &[(9., 6.), (15., 12.), (9., 18.)]),
            Icon::Left => draw(self, &[(15., 6.), (9., 12.), (15., 18.)]),
            Icon::Play | Icon::Example => {
                if matches!(kind, Icon::Example) {
                    self.ring(x, y, 9.5 * u, w, c);
                }
                draw(self, &[(9.5, 7.), (17., 12.), (9.5, 17.), (9.5, 7.)])
            }
            Icon::Stop => self.rect([x - 7. * u, y - 7. * u, 14. * u, 14. * u], 2. * u, c),
            Icon::Check => draw(self, &[(5., 12.), (10., 17.), (19., 7.)]),
            Icon::Cross => {
                draw(self, &[(6., 6.), (18., 18.)]);
                draw(self, &[(6., 18.), (18., 6.)])
            }
            Icon::Lock => {
                frame(self, 4.5, 10., 15., 11., 2.);
                arc(self, 12., 8., 4.5, 5., 180., 360.);
                draw(self, &[(7.5, 8.), (7.5, 10.)]);
                draw(self, &[(16.5, 8.), (16.5, 10.)]);
                pt(self, 12., 15.5, 1.1)
            }
            Icon::Clock => {
                self.ring(x, y, 9.5 * u, w, c);
                draw(self, &[(12., 6.), (12., 12.), (16., 14.)])
            }
            Icon::Computer => {
                frame(self, 3., 4.5, 18., 13.2, 1.4);
                draw(self, &[(1., 20.), (23., 20.)]);
                draw(
                    self,
                    &[
                        (7., 11.),
                        (9., 11.),
                        (10.5, 8.),
                        (13., 14.),
                        (14.5, 11.),
                        (17., 11.),
                    ],
                )
            }
            Icon::Router => {
                frame(self, 2., 14., 20., 6.5, 1.8);
                draw(self, &[(3.5, 7.), (3.5, 14.)]);
                draw(self, &[(20.5, 7.), (20.5, 14.)]);
                for a in [5.5, 8.5, 11.5] {
                    pt(self, a, 17.25, 0.76)
                }
                arc(self, 12., 10., 7., 7., 224., 316.);
                arc(self, 12., 10., 3.8, 3.8, 225., 315.);
                pt(self, 12., 10., 0.95)
            }
            Icon::Globe => {
                self.ring(x, y, 9.7 * u, w, c);
                arc(self, 12., 12., 4.6, 9.7, 0., 360.);
                draw(self, &[(2.3, 12.), (21.7, 12.)]);
            }
            Icon::Down => {
                draw(self, &[(12., 3.), (12., 16.)]);
                draw(self, &[(7., 11.), (12., 16.), (17., 11.)]);
                draw(self, &[(4., 17.), (4., 21.), (20., 21.), (20., 17.)]);
            }
        }
    }
}
