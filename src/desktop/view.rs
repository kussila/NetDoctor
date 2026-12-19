use super::{icons::Icon, model::*, paint::*};
use Action::*;
use netdoctor::{
    engine::Job, language::Language, localized, model::VERSION, summary::State as Link,
};
impl Canvas {
    fn card(&mut self, a: Area) {
        self.rect(a, 15., WHITE);
        self.outline(a, 15., 1., RULE);
    }

    fn control(&mut self, a: Area, key: Action, icon: Icon, label: &str, primary: bool) {
        let [x, y, w, h] = a;
        let hover = self.button(a, key);
        let (bg, fg) = if primary {
            (
                if self.pressed == Some(key) {
                    0x004e45
                } else if hover {
                    DEEP
                } else {
                    TEAL
                },
                WHITE,
            )
        } else {
            (
                if hover { MINT } else { WHITE },
                if hover { DEEP } else { INK },
            )
        };
        self.rect(a, 9., bg);
        if !primary {
            self.outline(a, 9., 1., if hover { TEAL } else { 0xcbd9db });
        }
        let start = x + (w - self.length(label, 15., BOLD) - 28.) / 2.;
        self.icon(icon, start + 9., y + h / 2., 19., fg);
        self.text(start + 28., y + h / 2. + 5., label, 15., fg, BOLD);
    }

    fn link(&mut self, x: f32, y: f32, key: Action, label: &str, right: bool) {
        let w = self.length(label, 14., BOLD) + 26.;
        let x = if right { x - w } else { x };
        let over = self.button([x - 4., y - 22., w + 8., 34.], key);
        let color = if over { DEEP } else { TEAL };
        if over {
            self.rect([x - 4., y - 22., w + 8., 34.], 6., MINT);
        }
        self.text(if right { x } else { x + 22. }, y, label, 14., color, BOLD);
        self.icon(
            if right { Icon::Right } else { Icon::Left },
            if right { x + w - 8. } else { x + 7. },
            y - 5.,
            16.,
            color,
        );
    }

    fn switch(&mut self, area: Area, labels: &[&str], idx: usize, key: fn(usize) -> Action) {
        let [x, y, w, h] = area;
        self.rect(area, 10., FAINT);
        let step = (w - 6.) / (labels.len() as f32);
        for (i, label) in labels.iter().enumerate() {
            let l = x + 3. + i as f32 * step;
            let a = [l, y + 3., step, h - 6.];
            let hover = self.button(a, key(i));
            if idx == i {
                self.rect(a, 8., WHITE);
                self.outline(a, 8., 1., 0xb9d8d2);
            } else if hover {
                self.rect(a, 7., 0xe1eeeb)
            }
            self.middle(
                l + step / 2.,
                y + h / 2. + 5.,
                label,
                14.,
                if i == idx { DEEP } else { TEXT },
                i == idx,
            );
        }
    }

    fn heading(&mut self, x: f32, name: &str, info: &str) {
        self.text(x, 65., name, 31., INK, BOLD);
        self.text(x, 94., info, 15., MUTED, REG)
    }

    fn nav(&mut self, s: &State) {
        let lang = s.language;
        let end = HEIGHT + self.dy;
        self.rect([0., -self.dy, 218., HEIGHT + 2. * self.dy], 0., WHITE);
        self.rect([217., -self.dy, 1., HEIGHT + 2. * self.dy], 0., RULE);
        self.logo(25., 34., 35.);
        self.text(70., 59., "NetDoctor", 22., INK, BOLD);
        let active = match s.screen {
            Screen::Detail => Screen::History,
            Screen::Live => {
                if s.live.as_ref().is_some_and(Live::monitor) {
                    Screen::Setup
                } else {
                    Screen::Home
                }
            }
            _ => s.screen,
        };
        for (i, (page, label, icon)) in [
            (
                Screen::Home,
                lang.text("Diagnostic", "Diagnostics"),
                Icon::Pulse,
            ),
            (
                Screen::Setup,
                lang.text("Surveillance", "Monitoring"),
                Icon::Timer,
            ),
            (
                Screen::History,
                lang.text("Mes rapports", "My reports"),
                Icon::Files,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 120. + i as f32 * 54.;
            let a = [14., y, 189., 45.];
            let hover = self.button(a, Go(page));
            let on = active == page;
            if on || hover {
                self.rect(a, 9., if on { MINT } else { FAINT });
            }
            let color = if on { DEEP } else { TEXT };
            self.icon(icon, 37., y + 22.5, 20., color);
            self.text(59., y + 28., label, 15., color, on);
            if s.live.as_ref().is_some_and(|l| {
                page == if l.monitor() {
                    Screen::Setup
                } else {
                    Screen::Home
                }
            }) {
                self.disc(185., y + 22.5, 4., TEAL);
            }
        }
        self.switch(
            [18., end - 222., 181., 39.],
            &["Français", "English"],
            usize::from(lang == Language::En),
            |i| SetLanguage([Language::Fr, Language::En][i]),
        );
        let a = [14., end - 171., 189., 42.];
        if self.button(a, Read(0)) {
            self.rect(a, 8., FAINT);
        }
        self.icon(Icon::Example, 37., end - 150., 18., MUTED);
        self.text(
            57.,
            end - 145.,
            lang.text("Voir un exemple", "View example"),
            14.,
            TEXT,
            REG,
        );
        self.rule(25., end - 112., 166.);
        self.icon(Icon::Lock, 34., end - 80., 17., MUTED);
        self.text(
            51.,
            end - 75.,
            lang.text("Vie privée", "Privacy"),
            14.,
            TEXT,
            BOLD,
        );
        self.text(
            26.,
            end - 49.,
            lang.text("Bilans sur ce PC", "Reports stay on this PC"),
            13.,
            MUTED,
            REG,
        );
        self.text(
            26.,
            end - 25.,
            &format!("Version {VERSION}"),
            12.,
            MUTED,
            REG,
        );
    }

    pub fn render(&mut self, s: &State) {
        self.clear();
        self.nav(s);
        let w = (self.width - 306.).min(850.);
        let x = 218. + (self.width - 218. - w) / 2.;
        match s.screen {
            Screen::Home => self.home(s, x, w),
            Screen::Setup => self.setup(s, x, w),
            Screen::Live => {
                if let Some(live) = &s.live {
                    self.live(live, x, w, s.language)
                }
            }
            Screen::History => self.history(s, x, w),
            Screen::Detail => {
                if let Some(d) = &s.detail {
                    self.detail(s, d, x, w)
                }
            }
        }
        if let Some((msg, _)) = &s.note {
            let a = [x, 632., w, 44.];
            self.rect(a, 11., INK);
            let mut txt = msg.chars().take(84).collect::<String>();
            if txt.len() < msg.len() {
                txt.push('…');
            }
            self.fit(x + 16., 659., w - 70., &txt, 14., WHITE);
            self.button([x + w - 47., 634., 44., 40.], CloseNote);
            self.icon(Icon::Cross, x + w - 26., 654., 19., WHITE);
        }
        self.focus_ring();
    }

    fn start_button(&mut self, s: &State, x: f32, y: f32, w: f32, text: &str) {
        let lang = s.language;
        if s.live.is_some() {
            self.control(
                [x, y, w, 48.],
                Go(Screen::Live),
                Icon::Pulse,
                lang.text("Voir le test en cours", "View current test"),
                true,
            );
        } else {
            self.control([x, y, w, 48.], Start, Icon::Play, text, true);
        }
    }

    fn home(&mut self, s: &State, x: f32, w: f32) {
        let lang = s.language;
        self.heading(
            x,
            lang.text("Ma connexion", "My connection"),
            lang.text(
                "Vérifiez la liaison entre votre ordinateur, votre box et Internet.",
                "Check the connection between your computer, your router and the internet.",
            ),
        );
        self.card([x, 125., w, 360.]);
        let mid = x + w / 2.;
        let gap = (w - 66.) / 3.;
        let centers = [mid - gap, mid, mid + gap];
        let local = s.mode == 2;
        let dns = s.mode == 3;
        for i in 0..2 {
            let mut a = centers[i] + 49.;
            while a < centers[i + 1] - 54. {
                self.line(&[(a, 203.), (a + 4., 203.)], 2., 0xabc6c6);
                a += 10.;
            }
        }
        let device = match s.interface.as_str() {
            "Wi-Fi" => "Wi-Fi",
            "Ethernet" => lang.text("Câble Ethernet", "Ethernet cable"),
            _ => lang.text("Cet appareil", "This device"),
        };
        for (i, (name, status, icon)) in [
            (lang.text("Ordinateur", "Computer"), device, Icon::Computer),
            (
                lang.text("Box", "Router"),
                if dns {
                    lang.text("Hors du test", "Not included")
                } else {
                    lang.text("À tester", "Ready to test")
                },
                Icon::Router,
            ),
            (
                "Internet",
                if local {
                    lang.text("Hors du test", "Not included")
                } else {
                    lang.text("À tester", "Ready to test")
                },
                Icon::Globe,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let cx = centers[i];
            let skip = (i == 2 && local) || (i == 1 && dns);
            self.disc(cx, 203., 41., if skip { FAINT } else { 0xe8f6f2 });
            self.icon(icon, cx, 203., 42., if skip { MUTED } else { TEAL });
            self.middle(cx, 273., name, 16., if skip { MUTED } else { INK }, BOLD);
            self.middle(cx, 295., status, 14., MUTED, REG);
        }
        self.rule(x + 26., 320., w - 52.);
        self.switch(
            [x + 25., 344., w - 50., 44.],
            &[
                lang.text("Rapide", "Quick"),
                lang.text("Approfondi", "Detailed"),
                lang.text("Box seule", "Router only"),
                lang.text("Noms des sites", "DNS lookup"),
            ],
            s.mode,
            Mode,
        );
        let txt = [
            lang.text(
                "3 contrôles de votre box et de l’accès à Internet.",
                "Check your router and internet access three times.",
            ),
            lang.text(
                "6 contrôles pour vérifier la connexion et la recherche des adresses des sites.",
                "Run six checks on your connection and website address lookups.",
            ),
            lang.text(
                "Seule la liaison entre ce PC et la box sera testée.",
                "Only test the connection between this PC and the router.",
            ),
            lang.text(
                "Comparez la recherche d’adresses sur ce PC, chez Google et Cloudflare.",
                "Compare DNS lookups on this PC with Google and Cloudflare.",
            ),
        ][s.mode];
        let button = 232.;
        self.para(
            x + 28.,
            if self.length(txt, 14., REG) > w - 79. - button {
                429.
            } else {
                439.
            },
            w - 79. - button,
            txt,
            14.,
            TEXT,
        );
        self.start_button(
            s,
            x + w - 26. - button,
            410.,
            button,
            lang.text("Lancer le diagnostic", "Run diagnostics"),
        );
        self.text(
            x,
            530.,
            lang.text("Dernier test", "Latest test"),
            18.,
            INK,
            BOLD,
        );
        self.link(
            x + w,
            530.,
            AllReports,
            lang.text("Tous les rapports", "All reports"),
            true,
        );
        if let Some(row) = s.rows.first() {
            self.row(row, [x, 549., w, 80.], true, lang);
        } else {
            self.card([x, 549., w, 80.]);
            self.icon(Icon::Clock, x + 32., 589., 22., MUTED);
            self.text(
                x + 59.,
                583.,
                lang.text("Aucun test enregistré", "No saved tests"),
                15.,
                INK,
                BOLD,
            );
            self.text(
                x + 59.,
                605.,
                lang.text(
                    "Votre premier bilan apparaîtra ici.",
                    "Your first result will appear here.",
                ),
                14.,
                MUTED,
                REG,
            );
        }
        self.text(
            x,
            656.,
            if local {
                lang.text(
                    "Ce test ne contacte aucun service Internet.",
                    "This test does not contact any internet services.",
                )
            } else {
                lang.text(
                    "Les tests Internet utilisent les services publics de Cloudflare et Google.",
                    "Internet checks use public services from Cloudflare and Google.",
                )
            },
            12.5,
            MUTED,
            REG,
        );
    }

    fn setup(&mut self, s: &State, x: f32, w: f32) {
        let lang = s.language;
        self.heading(
            x,
            lang.text("Surveiller ma connexion", "Monitor my connection"),
            lang.text(
                "Repérez les coupures et les ralentissements qui reviennent dans la journée.",
                "Find out when your connection drops or slows down during the day.",
            ),
        );
        self.card([x, 124., w, 379.]);
        self.text(
            x + 28.,
            166.,
            lang.text("Durée de la surveillance", "Monitoring duration"),
            17.,
            INK,
            BOLD,
        );
        self.switch(
            [x + 26., 184., w - 52., 48.],
            &DURATION.map(|(label, seconds)| {
                if seconds == 604800 {
                    lang.text(label, "7 days")
                } else {
                    label
                }
            }),
            s.duration,
            Duration,
        );
        self.text(
            x + 28.,
            274.,
            lang.text("Mesure toutes les", "Check every"),
            17.,
            INK,
            BOLD,
        );
        self.switch(
            [x + 26., 292., w - 52., 48.],
            &PERIOD.map(|x| x.0),
            s.period,
            Period,
        );
        self.text(
            x + 28.,
            371.,
            lang.text(
                "Une coupure entre deux contrôles peut passer inaperçue.",
                "Short interruptions between checks may go unnoticed.",
            ),
            14.,
            MUTED,
            REG,
        );
        self.rule(x + 26., 398., w - 52.);
        self.icon(Icon::Timer, x + 39., 450., 23., TEAL);
        self.text(
            x + 63.,
            446.,
            &localized!(
                lang,
                "{} contrôles prévus",
                "{} scheduled checks",
                DURATION[s.duration].1 / PERIOD[s.period].1
            ),
            16.,
            INK,
            BOLD,
        );
        self.text(
            x + 63.,
            467.,
            lang.text("Arrêt possible à tout moment", "You can stop at any time"),
            14.,
            MUTED,
            REG,
        );
        self.start_button(
            s,
            x + w - 284.,
            426.,
            258.,
            lang.text("Lancer la surveillance", "Start monitoring"),
        );
        self.text(
            x,
            555.,
            lang.text("Pendant la surveillance", "While monitoring"),
            18.,
            INK,
            BOLD,
        );
        self.para(
            x,
            583.,
            w,
            lang.text("Vous pouvez réduire la fenêtre. Gardez l’ordinateur allumé et évitez la mise en \
             veille. Les contrôles de la box, de Google et de Cloudflare seront enregistrés sur ce \
             PC.", "You can minimize this window. Keep your computer awake. NetDoctor saves the results for your router, Google and Cloudflare on this PC."),
            15.,
            TEXT,
        );
    }

    fn row(&mut self, r: &Row, a: Area, alone: bool, lang: Language) {
        let [x, y, w, h] = a;
        let cy = y + h / 2.;
        let hover = self.button(a, Read(r.id));
        if alone {
            self.card(a)
        }
        if hover {
            self.rect(a, if alone { 15. } else { 8. }, 0xedf7f5)
        }
        self.icon(
            if r.mode == "monitor" {
                Icon::Timer
            } else {
                Icon::Pulse
            },
            x + 31.,
            cy,
            21.,
            TEAL,
        );
        self.text(x + 56., cy - 3., lang.test_name(&r.mode), 15., INK, BOLD);
        self.text(x + 56., cy + 18., &r.time(lang), 13.5, MUTED, REG);
        self.text(
            x + w * 0.50,
            cy + 5.,
            lang.label(&r.interface),
            14.,
            TEXT,
            REG,
        );
        let count = if r.partial {
            lang.text("Partiel", "Partial").into()
        } else if r.count == 1 {
            lang.text("1 relevé", "1 reading").into()
        } else {
            localized!(lang, "{} relevés", "{} readings", r.count)
        };
        self.right(x + w - 60., cy + 5., &count, 14., TEXT, REG);
        self.icon(Icon::Right, x + w - 28., cy, 18., MUTED);
    }

    fn history(&mut self, s: &State, x: f32, w: f32) {
        let lang = s.language;
        self.heading(
            x,
            lang.text("Mes rapports", "My reports"),
            lang.text(
                "Choisissez un test pour lire son bilan ou créer un PDF.",
                "Choose a test to read its results or create a PDF.",
            ),
        );
        self.control(
            [x + w - 164., 33., 164., 42.],
            Folder,
            Icon::Folder,
            lang.text("Dossier PDF", "PDF folder"),
            false,
        );
        if s.rows.is_empty() {
            self.card([x, 135., w, 342.]);
            self.disc(x + w / 2., 216., 40., MINT);
            self.icon(Icon::Files, x + w / 2., 216., 39., TEAL);
            self.middle(
                x + w / 2.,
                299.,
                lang.text("Aucun test enregistré", "No saved tests"),
                22.,
                INK,
                BOLD,
            );
            self.middle(
                x + w / 2.,
                329.,
                lang.text(
                    "Les bilans de vos tests apparaîtront ici.",
                    "Your results will appear here.",
                ),
                15.,
                MUTED,
                REG,
            );
            self.control(
                [x + w / 2. - 111., 371., 222., 46.],
                Go(Screen::Home),
                Icon::Pulse,
                lang.text("Faire un diagnostic", "Run diagnostics"),
                true,
            );
            return;
        }
        let n = (s.rows.len() - s.offset).min(PAGE);
        self.card([x, 125., w, 16. + n as f32 * 72.]);
        for (i, row) in s.rows.iter().skip(s.offset).take(PAGE).enumerate() {
            let y = 133. + 72. * i as f32;
            if i > 0 {
                self.rule(x + 23., y, w - 46.)
            }
            self.row(row, [x + 7., y + 1., w - 14., 70.], false, lang);
        }
        let y = 182. + n as f32 * 72.;
        self.text(
            x,
            y,
            &localized!(
                lang,
                "{} à {} sur {}",
                "{} to {} of {}",
                s.offset + 1,
                s.offset + n,
                s.rows.len()
            ),
            14.,
            MUTED,
            REG,
        );
        if s.offset > 0 {
            self.link(
                x + w - 239.,
                y,
                Prev,
                lang.text("Précédents", "Previous"),
                false,
            );
        }
        if s.offset + n < s.rows.len() {
            self.link(x + w, y, Next, lang.text("Suivants", "Next"), true);
        }
    }

    fn detail(&mut self, s: &State, d: &Detail, x: f32, w: f32) {
        let lang = s.language;
        self.link(
            x,
            50.,
            Back,
            match s.back {
                Screen::History => lang.text("Mes rapports", "My reports"),
                Screen::Setup => lang.text("Surveillance", "Monitoring"),
                _ => lang.text("Diagnostic", "Diagnostics"),
            },
            false,
        );
        self.right(
            x + w,
            50.,
            if d.id == 0 {
                lang.text(
                    "EXEMPLE   /   DONNÉES FICTIVES",
                    "EXAMPLE   /   SIMULATED DATA",
                )
            } else if d.partial {
                lang.text("BILAN PARTIEL", "PARTIAL REPORT")
            } else {
                d.text(lang).name
            },
            14.,
            if d.id == 0 || d.partial { WARM } else { MUTED },
            BOLD,
        );
        let d = d.text(lang);
        self.fit(x, 104., w, &d.overview.headline, 28., INK);
        self.text(x, 134., &d.when, 14., MUTED, REG);
        self.card([x, 164., w, 383.]);
        let v = &d.overview;
        let ok = v.remote == Link::Responding && v.periods.is_empty();
        let (tint, fg) = if ok { (MINT, TEAL) } else { (0xf2f5f8, TEXT) };
        self.disc(x + 42., 207., 19., tint);
        self.icon(
            if ok { Icon::Check } else { Icon::Pulse },
            x + 42.,
            207.,
            21.,
            fg,
        );
        self.para(x + 76., 202., w - 108., &v.lead, 16., INK);
        self.rule(x + 26., 260., w - 52.);
        self.text(
            x + 27.,
            296.,
            lang.text("Où se situe le problème ?", "Where is the problem?"),
            17.,
            INK,
            BOLD,
        );
        self.para(x + 27., 323., w - 54., &v.location, 15., TEXT);
        self.text(
            x + 27.,
            402.,
            lang.text("Que faire maintenant ?", "What can I do next?"),
            17.,
            INK,
            BOLD,
        );
        self.para(x + 27., 429., w - 54., &v.action, 15., TEXT);
        self.rect([x + 1., 487., w - 2., 59.], 14., FAINT);
        self.fit(x + 27., 522., w - 54., &d.extra, 14., TEXT);
        if s.exporting {
            self.text(
                x,
                607.,
                lang.text("Création du PDF…", "Creating PDF…"),
                16.,
                TEAL,
                BOLD,
            )
        } else {
            self.control(
                [x, 575., 216., 49.],
                Pdf(true),
                Icon::Down,
                lang.text("Résumé PDF · 1 page", "Summary PDF · 1 page"),
                true,
            );
            self.control(
                [x + 230., 575., 235., 49.],
                Pdf(false),
                Icon::File,
                lang.text("Rapport PDF · 4 pages", "Full PDF · 4 pages"),
                false,
            );
        }
        self.control(
            [x + w - 163., 575., 163., 49.],
            Folder,
            Icon::Folder,
            lang.text("Dossier PDF", "PDF folder"),
            false,
        );
        self.text(
            x,
            655.,
            lang.text("Le PDF est enregistré sur votre ordinateur puis ouvert dans votre lecteur habituel.", "NetDoctor saves the PDF on your computer and opens it in your default viewer."),
            13.,
            MUTED,
            REG,
        );
    }

    fn live(&mut self, l: &Live, x: f32, w: f32, lang: Language) {
        let (name, timing, amount) = if let Job::Monitor { duration, interval } = l.job {
            let elapsed = l.start.elapsed().as_secs().min(duration);
            let left = duration - elapsed;
            (
                lang.text("Surveillance en cours", "Monitoring in progress"),
                localized!(
                    lang,
                    "Un contrôle toutes les {interval} s    ·    Temps \
                     restant {:02} h {:02} min {:02} s",
                    "Every {interval} s    ·    Time left {:02} h {:02} min {:02} s",
                    left / 3600,
                    left / 60 % 60,
                    left % 60
                ),
                elapsed as f32 / duration as f32,
            )
        } else {
            (
                lang.text("Diagnostic en cours", "Running diagnostics"),
                if l.done == 0 {
                    lang.text("Premier contrôle en cours…", "Running the first check…")
                        .into()
                } else {
                    localized!(
                        lang,
                        "{} contrôles terminés sur {}",
                        "{} of {} checks complete",
                        l.done,
                        l.total
                    )
                },
                l.done as f32 / l.total.max(1) as f32,
            )
        };
        self.heading(
            x,
            if l.stopping {
                lang.text("Enregistrement…", "Saving…")
            } else {
                name
            },
            &timing,
        );
        self.rect([x, 122., w, 6.], 3., RULE);
        self.rect([x, 122., (amount * w).max(5.), 6.], 3., TEAL);
        self.card([x, 154., w, 350.]);
        self.text(
            x + 26.,
            194.,
            if l.job == Job::Dns {
                lang.text("Recherche d’adresses", "Address lookup")
            } else {
                lang.text("Temps de réponse", "Response time")
            },
            18.,
            INK,
            BOLD,
        );
        self.right(
            x + w - 26.,
            194.,
            &localized!(
                lang,
                "{} relevé{}",
                "{} reading{}",
                l.done,
                if l.done == 1 { "" } else { "s" }
            ),
            14.,
            MUTED,
            REG,
        );
        let data = l.series.back().copied().unwrap_or_default();
        let from = if l.job == Job::Dns { 1 } else { 0 };
        let end = if l.job == Job::Local { 1 } else { 3 };
        let step = (w - 52.) / (end - from) as f32;
        for i in from..end {
            let left = x + 26. + step * (i - from) as f32;
            let c = [0x597080, TEAL, BLUE][i];
            self.disc(left + 5., 233., 4., c);
            self.text(
                left + 18.,
                238.,
                [lang.text("Box", "Router"), "Cloudflare", "Google"][i],
                14.,
                TEXT,
                REG,
            );
            let val = match data[i] {
                Reading::Ok(ms) => format!("{ms:.0} ms"),
                Reading::Failed => lang.text("Sans réponse", "No response").into(),
                Reading::Missing => {
                    if l.done == 0 {
                        lang.text("En attente", "Waiting").into()
                    } else {
                        lang.text("Indisponible", "Unavailable").into()
                    }
                }
            };
            self.text(
                left,
                270.,
                &val,
                20.,
                if matches!(data[i], Reading::Failed) {
                    WARM
                } else {
                    INK
                },
                BOLD,
            );
        }
        let high = l
            .series
            .iter()
            .flatten()
            .fold(50_f64, |h, v| {
                if let Reading::Ok(ms) = v {
                    h.max(*ms)
                } else {
                    h
                }
            })
            .ceil();
        for i in 0..=2 {
            let y = 309. + i as f32 * 63.;
            self.right(
                x + 77.,
                y + 4.,
                &format!("{:.0} ms", high * (2 - i) as f64 / 2.),
                12.,
                MUTED,
                REG,
            );
            self.rule(x + 87., y, w - 116.);
        }
        for i in from..end {
            let c = [0x597080, TEAL, BLUE][i];
            let mut last = None;
            for (n, entry) in l.series.iter().enumerate() {
                let cx = x + 88. + (w - 120.) * n as f32 / (l.series.len().max(2) - 1) as f32;
                if let Reading::Ok(ms) = entry[i] {
                    let pt = (cx, 435. - (ms / high) as f32 * 126.);
                    if let Some(prev) = last {
                        self.line(&[prev, pt], 2., c)
                    }
                    self.disc(cx, pt.1, 2.8, c);
                    last = Some(pt)
                } else {
                    last = None;
                }
            }
        }
        self.text(
            x + 26.,
            478.,
            lang.text(
                "Les 60 derniers relevés, du plus ancien au plus récent. \
             Les absences de réponse créent un espace.",
                "Latest 60 readings, oldest first. Gaps indicate missing replies.",
            ),
            13.,
            MUTED,
            REG,
        );
        self.para(
            x,
            556.,
            w - 265.,
            lang.text(
                "Vous pouvez consulter vos rapports pendant le test. \
             Les relevés terminés sont conservés.",
                "You can view reports during a test. Completed readings are saved.",
            ),
            15.,
            TEXT,
        );
        if !l.stopping {
            self.control(
                [x + w - 244., 535., 244., 49.],
                Stop,
                Icon::Stop,
                lang.text("Arrêter et enregistrer", "Stop and save"),
                false,
            )
        }
    }
}
