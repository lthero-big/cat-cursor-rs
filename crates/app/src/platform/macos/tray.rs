//! macOS 顶部菜单栏图标（`NSStatusItem`）与阶段一精简菜单。
use super::Result;
use image::{ImageBuffer, ImageFormat, Rgba};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem,
    NSSquareStatusItemLength, NSStatusBar, NSStatusItem,
};
use objc2_foundation::{ns_string, MainThreadMarker, NSData, NSObject, NSObjectProtocol, NSSize};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    ToggleEnabled,
    ToggleFollow,
    RandomOutfit,
    Quit,
}

#[derive(Default)]
struct TrayTargetIvars {
    commands: RefCell<VecDeque<TrayCommand>>,
    menu_open: Cell<bool>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = TrayTargetIvars]
    struct DeskPawTrayTarget;

    unsafe impl NSObjectProtocol for DeskPawTrayTarget {}

    unsafe impl NSMenuDelegate for DeskPawTrayTarget {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, _menu: &NSMenu) {
            self.ivars().menu_open.set(true);
        }

        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _menu: &NSMenu) {
            self.ivars().menu_open.set(false);
        }
    }

    impl DeskPawTrayTarget {
        #[unsafe(method(onEnable:))]
        fn on_enable(&self, _sender: Option<&AnyObject>) {
            self.ivars().commands.borrow_mut().push_back(TrayCommand::ToggleEnabled);
        }

        #[unsafe(method(onFollow:))]
        fn on_follow(&self, _sender: Option<&AnyObject>) {
            self.ivars().commands.borrow_mut().push_back(TrayCommand::ToggleFollow);
        }

        #[unsafe(method(onRandomOutfit:))]
        fn on_random_outfit(&self, _sender: Option<&AnyObject>) {
            self.ivars().commands.borrow_mut().push_back(TrayCommand::RandomOutfit);
        }

        #[unsafe(method(onQuit:))]
        fn on_quit(&self, _sender: Option<&AnyObject>) {
            self.ivars().commands.borrow_mut().push_back(TrayCommand::Quit);
        }
    }
);

impl DeskPawTrayTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TrayTargetIvars::default());
        unsafe { msg_send![super(this), init] }
    }
}

pub struct Tray {
    item: Retained<NSStatusItem>,
    _menu: Retained<NSMenu>,
    target: Retained<DeskPawTrayTarget>,
    enable_item: Retained<NSMenuItem>,
    follow_item: Retained<NSMenuItem>,
    random_item: Retained<NSMenuItem>,
}

impl Tray {
    pub fn new(mtm: MainThreadMarker) -> Result<Self> {
        let bar = NSStatusBar::systemStatusBar();
        let item = bar.statusItemWithLength(NSSquareStatusItemLength);
        if let Some(button) = item.button(mtm) {
            let png = paw_template_png()?;
            let data = NSData::with_bytes(&png);
            if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
                image.setSize(NSSize::new(18.0, 18.0));
                image.setTemplate(true);
                button.setImage(Some(&image));
            }
            button.setToolTip(Some(ns_string!("DeskPaw（桌爪）")));
        }

        let target = DeskPawTrayTarget::new(mtm);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("DeskPaw"));
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));

        let make_item = |title: &objc2_foundation::NSString, action: objc2::runtime::Sel| -> Retained<NSMenuItem> {
            let mi = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    title,
                    Some(action),
                    ns_string!(""),
                )
            };
            unsafe { mi.setTarget(Some(&target)) };
            mi
        };

        let enable_item = make_item(ns_string!("启用桌宠"), sel!(onEnable:));
        let follow_item = make_item(ns_string!("跟随光标"), sel!(onFollow:));
        let random_item = make_item(ns_string!("随机换装"), sel!(onRandomOutfit:));
        let stage2_item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                ns_string!("设置窗口（阶段二补齐）"),
                None,
                ns_string!(""),
            )
        };
        stage2_item.setEnabled(false);
        let quit_item = make_item(ns_string!("退出"), sel!(onQuit:));

        menu.addItem(&enable_item);
        menu.addItem(&follow_item);
        menu.addItem(&random_item);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&stage2_item);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&quit_item);
        item.setMenu(Some(&menu));

        Ok(Self { item, _menu: menu, target, enable_item, follow_item, random_item })
    }

    pub fn sync(&self, enabled: bool, follow: bool, can_dress: bool) {
        self.enable_item.setState(if enabled { NSControlStateValueOn } else { NSControlStateValueOff });
        self.follow_item.setState(if follow { NSControlStateValueOn } else { NSControlStateValueOff });
        self.random_item.setEnabled(enabled && can_dress);
    }

    pub fn take_commands(&self) -> Vec<TrayCommand> {
        self.target.ivars().commands.borrow_mut().drain(..).collect()
    }

    pub fn is_menu_open(&self) -> bool {
        self.target.ivars().menu_open.get()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

/// 生成 36×36（2x Retina，显示为 18×18 pt）的抗锯齿爪印模板 PNG，自动适配明暗菜单栏。
fn paw_template_png() -> Result<Vec<u8>> {
    const SIZE: u32 = 36;
    const SUB: u32 = 4;
    const TOTAL: f32 = (SUB * SUB) as f32;
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(SIZE, SIZE);
    for py in 0..SIZE {
        for px in 0..SIZE {
            let mut alpha = 0.0f32;
            for sy in 0..SUB {
                let y = py as f32 + (sy as f32 + 0.5) / SUB as f32;
                for sx in 0..SUB {
                    let x = px as f32 + (sx as f32 + 0.5) / SUB as f32;
                    let in_paw = crate::studio::PAW.iter().any(|&(a, b, r)| {
                        let u = x - a as f32;
                        let v = y - b as f32;
                        u * u + v * v <= (r as f32) * (r as f32)
                    });
                    if in_paw {
                        alpha += 1.0;
                    }
                }
            }
            let a = ((alpha / TOTAL) * 255.0).round().clamp(0.0, 255.0) as u8;
            img.put_pixel(px, py, Rgba([0, 0, 0, a]));
        }
    }
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_icon_png_is_valid_36x36_with_transparent_margin() {
        let png = paw_template_png().unwrap();
        let decoded = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (36, 36));
        assert_eq!(decoded.get_pixel(0, 0)[3], 0);
        let opaque = decoded.pixels().filter(|p| p[3] == 255).count();
        assert!(opaque > 150 && opaque < 900, "opaque={opaque}");
    }
}
