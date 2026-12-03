//! Icône de barre de menus native (`NSStatusItem`).
//!
//! Depuis macOS 26, les icônes de la barre de menus sont affichées par le
//! système : une vue ajoutée dans le bouton ne reçoit plus les clics
//! (c'est ce que fait `tray-icon`). On utilise donc le mécanisme officiel :
//! une cible/action sur le bouton du `NSStatusItem`.
#![allow(unused_unsafe)]

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{class, define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSScreen, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::{NSPoint, NSRect, NSString};

/// Point d'ancrage du popover, en points, origine en haut à gauche de l'écran principal.
#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    /// Centre horizontal de l'icône.
    pub x: f64,
    /// Bas de la barre de menus.
    pub y: f64,
    /// Bord droit de l'écran (pour ne pas déborder).
    pub screen_right: f64,
    pub screen_left: f64,
}

type Callback = Box<dyn Fn(Anchor)>;

/// Nom sous lequel macOS mémorise la position de l'icône (⌘ + glisser pour la déplacer).
const AUTOSAVE_NAME: &str = "TokenBar";

/// Position préférée au premier lancement, en points depuis le bord droit de l'écran :
/// 0 place l'icône le plus à droite possible, juste à gauche des icônes système
/// (Centre de contrôle, horloge). Si l'utilisateur a déjà déplacé l'icône, sa position est gardée.
const DEFAULT_POSITION: f64 = 0.0;

fn set_default_position() {
    let key = NSString::from_str(&format!("NSStatusItem Preferred Position {AUTOSAVE_NAME}"));
    unsafe {
        let defaults: *mut AnyObject = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let current: *mut AnyObject = msg_send![defaults, objectForKey: &*key];
        if current.is_null() {
            let _: () = msg_send![defaults, setDouble: DEFAULT_POSITION, forKey: &*key];
        }
    }
}

pub struct TargetIvars {
    callback: Callback,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TokenBarStatusTarget"]
    #[ivars = TargetIvars]
    struct Target;

    impl Target {
        #[unsafe(method(clicked:))]
        fn clicked(&self, sender: Option<&AnyObject>) {
            let _ = sender;
            let mtm = MainThreadMarker::from(self);
            (self.ivars().callback)(anchor(mtm, None));
        }
    }
);

pub struct StatusItem {
    item: Retained<NSStatusItem>,
    _target: Retained<Target>,
    mtm: MainThreadMarker,
}

impl StatusItem {
    /// Crée l'icône. `on_click` reçoit la position où placer le popover.
    pub fn new(title: &str, tooltip: &str, on_click: impl Fn(Anchor) + 'static) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        set_default_position();
        let item = unsafe { NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength) };
        unsafe { item.setAutosaveName(Some(&NSString::from_str(AUTOSAVE_NAME))) };
        let target: Retained<Target> = {
            let this = Target::alloc(mtm).set_ivars(TargetIvars { callback: Box::new(on_click) });
            unsafe { msg_send![super(this), init] }
        };
        let button = item.button(mtm)?;
        unsafe {
            button.setTitle(&NSString::from_str(title));
            button.setToolTip(Some(&NSString::from_str(tooltip)));
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(clicked:)));
        }
        Some(Self { item, _target: target, mtm })
    }

    pub fn set_title(&self, title: &str) {
        if let Some(button) = self.item.button(self.mtm) {
            unsafe { button.setTitle(&NSString::from_str(title)) };
        }
    }
}

/// Calcule où ouvrir le popover : sous l'icône si sa fenêtre est connue,
/// sinon sous la position de la souris, juste en dessous de la barre de menus.
fn anchor(mtm: MainThreadMarker, item: Option<&NSStatusItem>) -> Anchor {
    let screens = NSScreen::screens(mtm);
    let primary_h = screens.firstObject().map(|s| s.frame().size.height).unwrap_or(0.0);

    // Position de l'icône (fenêtre du bouton), sinon de la souris.
    let item_frame: Option<NSRect> = item
        .and_then(|i| i.button(mtm))
        .and_then(|b| b.window())
        .map(|w| w.frame())
        .filter(|f| f.size.width > 0.0 && f.size.height > 0.0);
    let point: NSPoint = match item_frame {
        Some(f) => NSPoint::new(f.origin.x + f.size.width / 2.0, f.origin.y + f.size.height / 2.0),
        None => unsafe { NSEvent::mouseLocation() },
    };

    // Écran qui contient ce point.
    let screen = screens
        .iter()
        .find(|s| {
            let f = s.frame();
            point.x >= f.origin.x
                && point.x <= f.origin.x + f.size.width
                && point.y >= f.origin.y
                && point.y <= f.origin.y + f.size.height
        })
        .or_else(|| NSScreen::mainScreen(mtm));

    let (menu_bottom, left, right) = match &screen {
        Some(s) => {
            let frame = s.frame();
            let visible = s.visibleFrame();
            // Le bas de la barre de menus = haut de la zone visible.
            let top_of_visible = visible.origin.y + visible.size.height;
            (top_of_visible, frame.origin.x, frame.origin.x + frame.size.width)
        }
        None => (primary_h - 24.0, 0.0, f64::MAX),
    };

    // Conversion repère Cocoa (origine en bas à gauche) -> haut à gauche.
    Anchor { x: point.x, y: primary_h - menu_bottom, screen_left: left, screen_right: right }
}
