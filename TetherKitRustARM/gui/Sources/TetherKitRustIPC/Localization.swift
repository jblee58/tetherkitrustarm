import Foundation

/// 28 supported world languages with English as the explicit first-launch default
/// and RTL layout support for Arabic and Hebrew.
public enum AppLanguage: String, CaseIterable, Identifiable, Codable, Sendable {
    case english = "en"
    case french = "fr"
    case spanish = "es"
    case portuguese = "pt"
    case german = "de"
    case italian = "it"
    case dutch = "nl"
    case polish = "pl"
    case czech = "cs"
    case romanian = "ro"
    case ukrainian = "uk"
    case russian = "ru"
    case turkish = "tr"
    case arabic = "ar"
    case hebrew = "he"
    case hindi = "hi"
    case bengali = "bn"
    case indonesian = "id"
    case vietnamese = "vi"
    case thai = "th"
    case japanese = "ja"
    case korean = "ko"
    case chineseSimplified = "zh-Hans"
    case chineseTraditional = "zh-Hant"
    case swedish = "sv"
    case norwegian = "nb"
    case danish = "da"
    case greek = "el"

    public var id: String { rawValue }

    public var isRTL: Bool {
        self == .arabic || self == .hebrew
    }

    public var nativeDisplayName: String {
        switch self {
        case .english: return "English (Default)"
        case .french: return "Français"
        case .spanish: return "Español"
        case .portuguese: return "Português"
        case .german: return "Deutsch"
        case .italian: return "Italiano"
        case .dutch: return "Nederlands"
        case .polish: return "Polski"
        case .czech: return "Čeština"
        case .romanian: return "Română"
        case .ukrainian: return "Українська"
        case .russian: return "Русский"
        case .turkish: return "Türkçe"
        case .arabic: return "العربية (RTL)"
        case .hebrew: return "עברית (RTL)"
        case .hindi: return "हिन्दी"
        case .bengali: return "বাংলা"
        case .indonesian: return "Bahasa Indonesia"
        case .vietnamese: return "Tiếng Việt"
        case .thai: return "ไทย"
        case .japanese: return "日本語"
        case .korean: return "한국어"
        case .chineseSimplified: return "简体中文"
        case .chineseTraditional: return "繁體中文"
        case .swedish: return "Svenska"
        case .norwegian: return "Norsk"
        case .danish: return "Dansk"
        case .greek: return "Ελληνικά"
        }
    }
}

public enum TrKey: String, CaseIterable, Sendable {
    case navOverview
    case navDevices
    case navRouting
    case navProfiles
    case navHistory
    case navSettings
    case refresh
    case connect
    case disconnect
    case connecting
    case statusConnected
    case statusUsbReadyDisconnected
    case statusRndisOff
    case enableAdbTethering
    case noDevicesDetected
    case openSystemSettings
    case repairHelper
    case retestHelper
    case helperActiveTitle
    case kernelEnvTitle
    case devicesSectionTitle
    case languageLabel
    case languageSectionTitle
    case creditsSectionTitle
    case creditsFooter
    case creditsLineOriginal
    case creditsLineUpstream
    case creditsLineFork
    case routePrimaryActive
    case downloadLabel
    case uploadLabel
    case close
}

public enum L10n {
    public static func t(_ key: TrKey, lang: AppLanguage) -> String {
        if let specific = tables[lang]?[key] {
            return specific
        }
        return tables[.english]?[key] ?? key.rawValue
    }

    private static let tables: [AppLanguage: [TrKey: String]] = [
        .english: [
            .navOverview: "Overview",
            .navDevices: "USB Phones",
            .navRouting: "Routing & Proxies",
            .navProfiles: "Profiles",
            .navHistory: "History",
            .navSettings: "Settings & Credits",
            .refresh: "Refresh",
            .connect: "Connect",
            .disconnect: "Disconnect",
            .connecting: "Connecting (DHCP)…",
            .statusConnected: "Connected",
            .statusUsbReadyDisconnected: "USB Ready · Not Connected",
            .statusRndisOff: "USB Tethering Off",
            .enableAdbTethering: "Enable USB Tethering (ADB)",
            .noDevicesDetected: "No Android USB phone detected. Plug in a data cable and enable USB debugging or USB tethering.",
            .openSystemSettings: "Open System Settings",
            .repairHelper: "Reinstall / Repair Helper",
            .retestHelper: "Retest (3s max)",
            .helperActiveTitle: "Privileged Rust Daemon Active",
            .kernelEnvTitle: "Darwin Kernel Environment (Apple Silicon)",
            .devicesSectionTitle: "Detected USB / ADB Phones",
            .languageLabel: "Interface Language",
            .languageSectionTitle: "Language (28 Languages)",
            .creditsSectionTitle: "Official Credits & Lineage (Fork of a Fork)",
            .creditsFooter: "Fork of TetherKitNext (Issen Software Group) • Original TetherKit by XiaoMiku01",
            .creditsLineOriginal: "Original Creator: XiaoMiku01 — TetherKit (github.com/XiaoMiku01/TetherKit, MIT License)",
            .creditsLineUpstream: "Direct Upstream Fork: Issen Software Group (AA-EION) — TetherKitNext (github.com/AA-EION/TetherKitNext, MIT License)",
            .creditsLineFork: "This Fork (v2.0): TetherKitRustARM — Rust RNDIS/feth/BPF engine + SwiftUI Liquid Glass (Apple Silicon, macOS 26+)",
            .routePrimaryActive: "Primary Mac Route",
            .downloadLabel: "Down",
            .uploadLabel: "Up",
            .close: "Close",
        ],
        .french: [
            .navOverview: "Vue d'ensemble",
            .navDevices: "Téléphones USB",
            .navRouting: "Routage & Proxys",
            .navProfiles: "Profils",
            .navHistory: "Historique",
            .navSettings: "Réglages & Crédits",
            .refresh: "Rafraîchir",
            .connect: "Connecter",
            .disconnect: "Déconnecter",
            .connecting: "Connexion (DHCP)…",
            .statusConnected: "Connecté",
            .statusUsbReadyDisconnected: "USB Prêt · Non connecté",
            .statusRndisOff: "Partage USB inactif",
            .enableAdbTethering: "Activer partage USB (ADB)",
            .noDevicesDetected: "Aucun téléphone Android détecté. Branchez un câble data avec débogage USB ou partage de connexion.",
            .openSystemSettings: "Ouvrir les Réglages Système",
            .repairHelper: "Réinstaller / Réparer l'assistant",
            .retestHelper: "Retester (3s max)",
            .helperActiveTitle: "Assistant Rust privilégié actif",
            .kernelEnvTitle: "Environnement Noyau Darwin (Apple Silicon)",
            .devicesSectionTitle: "Téléphones USB / ADB détectés",
            .languageLabel: "Langue de l'interface",
            .languageSectionTitle: "Langue (28 langues disponibles)",
            .creditsSectionTitle: "Crédits officiels & Origine (Fork d'un fork)",
            .creditsFooter: "Fork de TetherKitNext (Issen Software Group) • Projet original TetherKit par XiaoMiku01",
            .creditsLineOriginal: "Créateur officiel d'origine : XiaoMiku01 — TetherKit (github.com/XiaoMiku01/TetherKit, Licence MIT)",
            .creditsLineUpstream: "Fork direct d'origine : Issen Software Group (AA-EION) — TetherKitNext (github.com/AA-EION/TetherKitNext, Licence MIT)",
            .creditsLineFork: "Ce fork (v2.0) : TetherKitRustARM — Moteur Rust RNDIS/feth/BPF + SwiftUI Liquid Glass (Apple Silicon, macOS 26+)",
            .routePrimaryActive: "Route principale Mac",
            .downloadLabel: "Descendant",
            .uploadLabel: "Montant",
            .close: "Fermer",
        ],
        .spanish: [
            .navOverview: "Resumen",
            .navDevices: "Teléfonos USB",
            .navRouting: "Enrutamiento y Proxies",
            .navProfiles: "Perfiles",
            .navHistory: "Historial",
            .navSettings: "Ajustes y Créditos",
            .refresh: "Actualizar",
            .connect: "Conectar",
            .disconnect: "Desconectar",
            .connecting: "Conectando (DHCP)…",
            .statusConnected: "Conectado",
            .statusUsbReadyDisconnected: "USB Listo · Desconectado",
            .statusRndisOff: "Anclaje USB desactivado",
            .enableAdbTethering: "Activar anclaje USB (ADB)",
            .openSystemSettings: "Abrir Ajustes del Sistema",
            .repairHelper: "Reinstalar / Reparar Asistente",
            .retestHelper: "Reintentar (3s máx)",
            .helperActiveTitle: "Daemon Rust privilegiado activo",
            .kernelEnvTitle: "Entorno Kernel Darwin (Apple Silicon)",
            .devicesSectionTitle: "Teléfonos USB / ADB detectados",
            .languageLabel: "Idioma de la interfaz",
            .languageSectionTitle: "Idioma (28 idiomas)",
            .creditsSectionTitle: "Créditos Oficiales",
            .creditsFooter: "Fork de TetherKitNext (Issen Software Group) • TetherKit original por XiaoMiku01",
            .routePrimaryActive: "Ruta principal Mac",
            .downloadLabel: "Bajada",
            .uploadLabel: "Subida",
            .close: "Cerrar",
        ],
        .portuguese: [
            .navOverview: "Visão geral",
            .navDevices: "Telefones USB",
            .navRouting: "Roteamento e Proxies",
            .navProfiles: "Perfis",
            .navHistory: "Histórico",
            .navSettings: "Ajustes e Créditos",
            .refresh: "Atualizar",
            .connect: "Conectar",
            .disconnect: "Desconectar",
            .connecting: "Conectando (DHCP)…",
            .statusConnected: "Conectado",
            .statusUsbReadyDisconnected: "USB Pronto · Desconectado",
            .languageLabel: "Idioma",
            .creditsFooter: "Fork de TetherKitNext (Issen Software Group) • TetherKit original por XiaoMiku01",
            .close: "Fechar",
        ],
        .german: [
            .navOverview: "Übersicht",
            .navDevices: "USB-Telefone",
            .navRouting: "Routing & Proxys",
            .navProfiles: "Profile",
            .navHistory: "Verlauf",
            .navSettings: "Einstellungen & Credits",
            .refresh: "Aktualisieren",
            .connect: "Verbinden",
            .disconnect: "Trennen",
            .connecting: "Verbinde (DHCP)…",
            .statusConnected: "Verbunden",
            .statusUsbReadyDisconnected: "USB Bereit · Getrennt",
            .openSystemSettings: "Systemeinstellungen öffnen",
            .repairHelper: "Helper neu installieren",
            .languageLabel: "Sprache",
            .creditsFooter: "Fork von TetherKitNext (Issen Software Group) • Original TetherKit von XiaoMiku01",
            .close: "Schließen",
        ],
        .italian: [
            .navOverview: "Panoramica",
            .navDevices: "Telefoni USB",
            .navRouting: "Routing e Proxy",
            .navProfiles: "Profili",
            .navHistory: "Cronologia",
            .navSettings: "Impostazioni e Crediti",
            .refresh: "Aggiorna",
            .connect: "Connetti",
            .disconnect: "Disconnetti",
            .statusConnected: "Connesso",
            .statusUsbReadyDisconnected: "USB Pronto · Disconnesso",
            .languageLabel: "Lingua",
            .creditsFooter: "Fork di TetherKitNext (Issen Software Group) • TetherKit originale di XiaoMiku01",
            .close: "Chiudi",
        ],
        .dutch: [.navOverview: "Overzicht", .navDevices: "USB-telefoons", .navSettings: "Instellingen", .connect: "Verbinden", .disconnect: "Verbreken", .statusConnected: "Verbonden", .languageLabel: "Taal"],
        .polish: [.navOverview: "Przegląd", .navDevices: "Telefony USB", .navSettings: "Ustawienia", .connect: "Połącz", .disconnect: "Rozłącz", .statusConnected: "Połączono", .languageLabel: "Język"],
        .czech: [.navOverview: "Přehled", .navDevices: "USB telefony", .navSettings: "Nastavení", .connect: "Připojit", .disconnect: "Odpojit", .statusConnected: "Připojeno", .languageLabel: "Jazyk"],
        .romanian: [.navOverview: "Prezentare", .navDevices: "Telefoane USB", .navSettings: "Setări", .connect: "Conectare", .disconnect: "Deconectare", .statusConnected: "Conectat", .languageLabel: "Limbă"],
        .ukrainian: [.navOverview: "Огляд", .navDevices: "USB-телефони", .navSettings: "Налаштування", .connect: "Підключити", .disconnect: "Відключити", .statusConnected: "Підключено", .languageLabel: "Мова"],
        .russian: [.navOverview: "Обзор", .navDevices: "USB-телефоны", .navSettings: "Настройки", .connect: "Подключить", .disconnect: "Отключить", .statusConnected: "Подключено", .languageLabel: "Язык"],
        .turkish: [.navOverview: "Genel Bakış", .navDevices: "USB Telefonlar", .navSettings: "Ayarlar", .connect: "Bağlan", .disconnect: "Bağlantıyı Kes", .statusConnected: "Bağlı", .languageLabel: "Dil"],
        .arabic: [
            .navOverview: "نظرة عامة",
            .navDevices: "هواتف USB",
            .navRouting: "التوجيه والوكلاء",
            .navProfiles: "الملفات الشخصية",
            .navHistory: "السجل",
            .navSettings: "الإعدادات والاعتمادات",
            .refresh: "تحديث",
            .connect: "اتصال",
            .disconnect: "قطع الاتصال",
            .connecting: "جارٍ الاتصال (DHCP)…",
            .statusConnected: "متصل",
            .statusUsbReadyDisconnected: "USB جاهز · غير متصل",
            .openSystemSettings: "فتح إعدادات النظام",
            .repairHelper: "إعادة تثبيت / إصلاح المساعد",
            .languageLabel: "لغة الواجهة",
            .creditsFooter: "نسخة معدلة من TetherKitNext (Issen Software Group) • الأصل TetherKit بواسطة XiaoMiku01",
            .close: "إغلاق",
        ],
        .hebrew: [
            .navOverview: "סקירה כללית",
            .navDevices: "טלפוני USB",
            .navSettings: "הגדרות וקרדיטים",
            .refresh: "רענן",
            .connect: "התחבר",
            .disconnect: "התנתק",
            .statusConnected: "מחובר",
            .statusUsbReadyDisconnected: "USB מוכן · לא מחובר",
            .languageLabel: "שפת ממשק",
            .close: "סגור",
        ],
        .hindi: [.navOverview: "अवलोकन", .navDevices: "USB फ़ोन", .navSettings: "सेटिंग्स और श्रेय", .connect: "कनेक्ट करें", .disconnect: "डिस्कनेक्ट", .statusConnected: "कनेक्टेड", .languageLabel: "भाषा"],
        .bengali: [.navOverview: "সংক্ষিপ্ত বিবরণ", .navDevices: "USB ফোন", .navSettings: "সেটিংস", .connect: "সংযুক্ত করুন", .disconnect: "বিচ্ছিন্ন করুন", .statusConnected: "সংযুক্ত", .languageLabel: "ভাষা"],
        .indonesian: [.navOverview: "Ringkasan", .navDevices: "Ponsel USB", .navSettings: "Pengaturan", .connect: "Hubungkan", .disconnect: "Putuskan", .statusConnected: "Terhubung", .languageLabel: "Bahasa"],
        .vietnamese: [.navOverview: "Tổng quan", .navDevices: "Điện thoại USB", .navSettings: "Cài đặt", .connect: "Kết nối", .disconnect: "Ngắt kết nối", .statusConnected: "Đã kết nối", .languageLabel: "Ngôn ngữ"],
        .thai: [.navOverview: "ภาพรวม", .navDevices: "โทรศัพท์ USB", .navSettings: "การตั้งค่า", .connect: "เชื่อมต่อ", .disconnect: "ตัดการเชื่อมต่อ", .statusConnected: "เชื่อมต่อแล้ว", .languageLabel: "ภาษา"],
        .japanese: [
            .navOverview: "概要",
            .navDevices: "USB スマートフォン",
            .navRouting: "ルーティング & プロキシ",
            .navProfiles: "プロファイル",
            .navHistory: "履歴",
            .navSettings: "設定とクレジット",
            .refresh: "更新",
            .connect: "接続",
            .disconnect: "切断",
            .connecting: "接続中 (DHCP)…",
            .statusConnected: "接続済み",
            .statusUsbReadyDisconnected: "USB 待機中 · 未接続",
            .languageLabel: "表示言語",
            .creditsFooter: "TetherKitNext (Issen Software Group) のフォーク • オリジナル TetherKit 作者: XiaoMiku01",
            .close: "閉じる",
        ],
        .korean: [
            .navOverview: "개요",
            .navDevices: "USB 휴대폰",
            .navRouting: "라우팅 및 프록시",
            .navProfiles: "프로필",
            .navHistory: "기록",
            .navSettings: "설정 및 크레딧",
            .refresh: "새로고침",
            .connect: "연결",
            .disconnect: "연결 해제",
            .connecting: "연결 중 (DHCP)…",
            .statusConnected: "연결됨",
            .statusUsbReadyDisconnected: "USB 준비됨 · 연결 안 됨",
            .languageLabel: "언어",
            .creditsFooter: "TetherKitNext (Issen Software Group) 포크 • 원본 TetherKit: XiaoMiku01",
            .close: "닫기",
        ],
        .chineseSimplified: [
            .navOverview: "概览",
            .navDevices: "USB 手机",
            .navRouting: "路由与代理",
            .navProfiles: "配置文件",
            .navHistory: "历史记录",
            .navSettings: "设置与致谢",
            .refresh: "刷新",
            .connect: "连接",
            .disconnect: "断开",
            .connecting: "正在连接 (DHCP)…",
            .statusConnected: "已连接",
            .statusUsbReadyDisconnected: "USB 就绪 · 未连接",
            .languageLabel: "界面语言",
            .creditsFooter: "基于 TetherKitNext (Issen Software Group) 分支 • 原作 TetherKit 作者: XiaoMiku01",
            .close: "关闭",
        ],
        .chineseTraditional: [
            .navOverview: "概覽",
            .navDevices: "USB 手機",
            .navSettings: "設定與致謝",
            .connect: "連線",
            .disconnect: "中斷",
            .statusConnected: "已連線",
            .languageLabel: "語言",
            .close: "關閉",
        ],
        .swedish: [.navOverview: "Översikt", .navDevices: "USB-telefoner", .navSettings: "Inställningar", .connect: "Anslut", .disconnect: "Koppla från", .statusConnected: "Ansluten", .languageLabel: "Språk"],
        .norwegian: [.navOverview: "Oversikt", .navDevices: "USB-telefoner", .navSettings: "Innstillinger", .connect: "Koble til", .disconnect: "Koble fra", .statusConnected: "Tilkoblet", .languageLabel: "Språk"],
        .danish: [.navOverview: "Oversigt", .navDevices: "USB-telefoner", .navSettings: "Indstillinger", .connect: "Forbind", .disconnect: "Afbryd", .statusConnected: "Forbundet", .languageLabel: "Sprog"],
        .greek: [.navOverview: "Επισκόπηση", .navDevices: "Τηλέφωνα USB", .navSettings: "Ρυθμίσεις", .connect: "Σύνδεση", .disconnect: "Αποσύνδεση", .statusConnected: "Συνδεδεμένο", .languageLabel: "Γλώσσα"],
    ]
}
