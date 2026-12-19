//! Presentation only. Stored session values stay independent of the selected language.
use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Language {
    #[default]
    Fr,
    En,
}

impl Language {
    pub fn load(root: &Path) -> Self {
        match fs::read_to_string(root.join("language.txt")) {
            Ok(code) if code.trim().eq_ignore_ascii_case("en") => Self::En,
            _ => Self::Fr,
        }
    }

    pub fn save(self, root: &Path) -> io::Result<()> {
        fs::create_dir_all(root)?;
        fs::write(root.join("language.txt"), self.text("fr", "en"))
    }

    pub const fn text<'a>(self, fr: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Fr => fr,
            Self::En => en,
        }
    }

    pub fn test_name(self, mode: &str) -> &'static str {
        match mode {
            "check" => self.text("Diagnostic rapide", "Quick check"),
            "check --full" => self.text("Diagnostic approfondi", "Detailed check"),
            "check --local" => self.text("Test de la box", "Router test"),
            "monitor" => self.text("Surveillance", "Monitoring"),
            "dns" => self.text("Comparaison DNS", "DNS comparison"),
            "ping" => self.text("Temps de réponse", "Response time"),
            "trace" => self.text("Trajet réseau", "Network route"),
            "demo" => self.text("Exemple fictif", "Offline example"),
            _ => self.text("Test de connexion", "Connection test"),
        }
    }

    pub fn value(self, v: Option<f64>) -> String {
        v.map_or_else(|| self.text("n.d.", "N/A").into(), |n| format!("{n:.1}"))
    }

    // Names and messages from the engine, including older SQLite sessions. Never
    // translate arbitrary user input such as a provider name or a file path.
    pub fn label(self, value: &str) -> &str {
        if self == Self::Fr {
            return value;
        }
        match value {
            "Système" => "System",
            "Passerelle" => "Gateway",
            "DNS système" => "System DNS",
            "Autre" => "Other",
            "Hors Windows" => "Non-Windows",
            "Indéterminée" => "Unknown",
            "ouverte" => "open",
            "terminée" => "completed",
            "arrêtée" => "stopped",
            "erreur" => "error",
            "simulation" => "simulation",
            "Échecs TCP simultanés" => "Simultaneous TCP failures",
            "Horloge modifiée" => "Clock changed",
            "Mesures interrompues" => "Gap in readings",
            "Écho reçu" => "Echo reply",
            "Réponse" => "Reply",
            "Délai dépassé" => "Timed out",
            "Réponse invalide" => "Invalid reply",
            "Saut intermédiaire" => "Intermediate hop",
            "ICMP indisponible" => "ICMP unavailable",
            "IP Helper indisponible" => "IP Helper unavailable",
            "Windows requis" => "Windows required",
            "Aucune passerelle IPv4 identifiée" => "No IPv4 gateway found",
            "Connexion impossible" => "Connection failed",
            "Connexion établie" => "Connected",
            "Résolution impossible" => "Lookup failed",
            "Adresse IPv4" => "IPv4 address",
            "Aucune adresse A" => "No A record",
            "Nom invalide" => "Invalid name",
            "DNS illisible" => "Unreadable DNS reply",
            "Réponse DNS inattendue" => "Unexpected DNS reply",
            "Réponse tronquée" => "Truncated reply",
            "Pas de réponse A exploitable" => "No usable A record",
            "Encodage DNS" => "DNS encoding error",
            "Socket indisponible" => "Socket unavailable",
            "Route indisponible" => "Route unavailable",
            "Envoi impossible" => "Send failed",
            "Réception impossible" => "Receive failed",
            "Réponse A" => "A record",
            "TLS indisponible" => "TLS unavailable",
            "Échec HTTPS ou résolution" => "HTTPS or DNS failure",
            "Statut HTTP inattendu" => "Unexpected HTTP status",
            "Lecture HTTPS" => "HTTPS read error",
            "Réponse trop longue" => "Reply too long",
            "HTTP 200 et réponse A" => "HTTP 200 with A record",
            "Aucune mesure. Lancez netdoctor check ou netdoctor demo." => {
                "No readings. Run netdoctor check or netdoctor demo."
            }
            "Session introuvable" => "Session not found",
            "Aucune série complète dans cette session" => "No complete checks in this session",
            "Durée ou intervalle invalide" => "Invalid duration or interval",
            "Intervalle trop court" => "The interval is too short",
            "Nombre de tests invalide" => "Invalid number of tests",
            "Catalogue incomplet" => "Incomplete target list",
            "Aucune mesure" => "No readings",
            "Base créée par une version plus récente" => "A newer version created this database",
            "Export créé mais empreinte non enregistrée" => {
                "File exported but the checksum could not be saved"
            }
            _ => value,
        }
    }
}

/// Both templates are checked by the compiler, including captured variables.
#[macro_export]
macro_rules! localized {
    ($language:expr, $fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $language {
            $crate::language::Language::Fr => format!($fr $(, $arg)*),
            $crate::language::Language::En => format!($en $(, $arg)*),
        }
    };
}

impl Language {
    pub fn error(self, error: &anyhow::Error) -> String {
        if self == Self::Fr {
            return format!("Erreur : {error:#}");
        }
        let msg = error.to_string();
        let detail = if msg.starts_with("Configuration invalide") {
            "Invalid settings. Check config.toml."
        } else if msg.starts_with("Création impossible") {
            "Could not create the file. Check the folder and choose an unused name."
        } else if msg.starts_with("Durée attendue") || msg.starts_with("Unité attendue") {
            "Enter a valid duration in seconds, minutes, hours or days."
        } else {
            self.label(&msg)
        };
        format!("Error: {detail}")
    }
}
