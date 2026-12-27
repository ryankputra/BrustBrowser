#![cfg(target_os = "windows")]

use std::cell::RefCell;
use std::rc::Rc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED, ICoreWebView2DownloadOperation,
};

use crate::state::js_str;

pub struct DlEntry {
    pub id: u64,
    pub url: String,
    pub path: String,
    pub op: ICoreWebView2DownloadOperation,
    pub done: bool,
}

pub type DownloadList = Rc<RefCell<Vec<DlEntry>>>;

pub fn new_list() -> DownloadList {
    Rc::new(RefCell::new(Vec::new()))
}

fn dl_file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or("file").to_string()
}

pub fn poll_downloads(dls: &DownloadList, bar: &wry::WebView) {
    let mut list = dls.borrow_mut();
    for d in list.iter_mut() {
        if d.done {
            continue;
        }
        unsafe {
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
            let _ = d.op.State(&mut state);
            let mut received: i64 = 0;
            let mut total: i64 = 0;
            let _ = d.op.BytesReceived(&mut received);
            let _ = d.op.TotalBytesToReceive(&mut total);
            let st = if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                "done"
            } else if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                "failed"
            } else {
                "progress"
            };
            if st != "progress" {
                d.done = true;
            }
            let js = format!(
                "window.__dlEvent&&window.__dlEvent({{id:{},url:{},name:{},path:{},received:{},total:{},state:{}}});",
                d.id,
                js_str(&d.url),
                js_str(&dl_file_name(&d.path)),
                js_str(&d.path),
                received.max(0),
                total.max(0),
                js_str(st)
            );
            let _ = bar.evaluate_script(&js);
        }
    }
    list.retain(|d| !d.done);
}

pub fn cancel_download(dls: &DownloadList, id: u64) {
    let mut list = dls.borrow_mut();
    if let Some(d) = list.iter_mut().find(|d| d.id == id) {
        unsafe {
            let _ = d.op.Cancel();
        }
    }
}
