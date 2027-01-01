mod expr;
mod fix;
mod map;
mod page;
mod png;

use std::cell::RefCell;

use expr::split;
use page::{Job, Page};

#[link(wasm_import_module = "js")]
extern "C" {
    fn set(id: *const u8, n: usize, key: *const u8, k: usize, val: *const u8, v: usize);
    fn get(id: *const u8, n: usize, key: *const u8, k: usize) -> f64;
    fn call(id: *const u8, n: usize, key: *const u8, k: usize);
    fn draw(id: *const u8, n: usize, px: *const u32, w: usize, h: usize);
    fn post(worker: usize, job: *const u8, n: usize);
    fn link(s: *const u8, n: usize);
    fn later(ms: i32);
    fn file(p: *const u8, n: usize);
}

pub mod js {
    pub fn set(id: &str, key: &str, val: &str) {
        unsafe { super::set(id.as_ptr(), id.len(), key.as_ptr(), key.len(), val.as_ptr(), val.len()) }
    }

    pub fn get(id: &str, key: &str) -> f64 {
        unsafe { super::get(id.as_ptr(), id.len(), key.as_ptr(), key.len()) }
    }

    pub fn call(id: &str, key: &str) {
        unsafe { super::call(id.as_ptr(), id.len(), key.as_ptr(), key.len()) }
    }

    pub fn draw(id: &str, px: &[u32], w: usize) {
        unsafe { super::draw(id.as_ptr(), id.len(), px.as_ptr(), w, px.len() / w) }
    }

    pub fn post(worker: usize, job: &[u8]) {
        unsafe { super::post(worker, job.as_ptr(), job.len()) }
    }

    pub fn link(s: &str) {
        unsafe { super::link(s.as_ptr(), s.len()) }
    }

    pub fn file(b: &[u8]) {
        unsafe { super::file(b.as_ptr(), b.len()) }
    }

    pub fn later(ms: i32) {
        unsafe { super::later(ms) }
    }
}

thread_local! {
    static BUF: RefCell<Vec<u8>> = RefCell::default();
    static PAGE: RefCell<Page> = RefCell::default();
    static JOB: RefCell<Job> = RefCell::default();
}

fn page<R>(f: impl FnOnce(&mut Page) -> R) -> R {
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let r = f(&mut p);
        p.flush();
        r
    })
}

fn text() -> String {
    BUF.with(|b| String::from_utf8_lossy(&b.borrow()).into())
}

#[no_mangle]
pub extern "C" fn buf(n: usize) -> *mut u8 {
    BUF.with(|b| {
        let mut b = b.borrow_mut();
        b.resize(n, 0);
        b.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn work() -> usize {
    BUF.with(|b| {
        let mut b = b.borrow_mut();
        *b = JOB.with(|j| j.borrow_mut().run(&b));
        b.len()
    })
}

#[no_mangle]
pub extern "C" fn out() -> *const u8 {
    BUF.with(|b| b.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn done(worker: usize) {
    page(|p| BUF.with(|b| p.done(worker, &b.borrow())));
}

#[no_mangle]
pub extern "C" fn start(workers: usize, dpr: f64) {
    page(|p| p.start(workers, dpr, &text()));
}

#[no_mangle]
pub extern "C" fn ready(worker: usize) {
    page(|p| p.ready(worker));
}

#[no_mangle]
pub extern "C" fn thumb(i: usize) {
    page(|p| p.thumb(i));
}

#[no_mangle]
pub extern "C" fn hash() {
    page(|p| p.hash(&text()));
}

#[no_mangle]
pub extern "C" fn save() {
    page(|p| p.save());
}

#[no_mangle]
pub extern "C" fn resize(dpr: f64) {
    page(|p| p.resize(dpr));
}

#[no_mangle]
pub extern "C" fn input() {
    page(|p| p.parse(text()));
}

#[no_mangle]
pub extern "C" fn slide() {
    page(|p| p.slide());
}

#[no_mangle]
pub extern "C" fn button() {
    page(|p| p.press(&text(), false));
}

#[no_mangle]
pub extern "C" fn key(shift: bool, hold: bool, free: bool) -> bool {
    page(|p| p.key(&text(), shift, hold, free))
}

#[no_mangle]
pub extern "C" fn down(id: i32, x: f64, y: f64) {
    page(|p| p.down(id, x, y));
}

#[no_mangle]
pub extern "C" fn drag(id: i32, x: f64, y: f64, mouse: bool) {
    page(|p| p.drag(id, x, y, mouse));
}

#[no_mangle]
pub extern "C" fn up(id: i32, tap: bool, touch: bool) {
    page(|p| p.up(id, tap, touch));
}

#[no_mangle]
pub extern "C" fn leave() {
    page(|p| p.leave());
}

#[no_mangle]
pub extern "C" fn unpin() {
    page(|p| p.unpin());
}

#[no_mangle]
pub extern "C" fn wheel(x: f64, y: f64, d: f64, lines: bool, pinch: bool) -> bool {
    page(|p| p.wheel(x, y, d, lines, pinch))
}
