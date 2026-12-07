//! File search for the launcher. Everything (voidtools) when it's running: instant and
//! every drive, through its window-message IPC (QUERY2, `everything_ipc.h`). Otherwise
//! Windows' search index (the `Search.CollatorDSO` OLE DB provider, as Explorer's search
//! uses), which covers the indexed places: the user's folders by default.
//!
//! One worker thread answers the latest request only (typing sends one per pause) and
//! publishes `file-search` = { query, hits, source }. Hits are ranked by how the name
//! matches (the whole name, its start, a word's start, anywhere), then the newest.
//! Places nobody launches from are left out: AppData, `node_modules`, hidden dot
//! folders, the recycle bin and Windows' own folder.

use crate::hub;
use serde::Serialize;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// How many hits the launcher gets.
pub const LIMIT: usize = 8;
/// How many candidates a backend returns before ranking.
const CANDIDATES: usize = 80;

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileHit {
    pub path: String,
    pub name: String,
    pub folder: bool,
    /// Newer is larger (FILETIME, or the backend's own order).
    #[serde(skip)]
    modified: u64,
}

#[derive(Serialize, Clone, PartialEq, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileResults {
    pub query: String,
    pub hits: Vec<FileHit>,
    /// "everything" or "windows" ("" before a search).
    pub source: String,
}

static TX: OnceLock<Mutex<Sender<String>>> = OnceLock::new();

/// Look for files matching `query` (the answer arrives as `file-search`).
pub fn search(query: &str) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(query.trim().to_string());
    }
}

pub fn init() {
    hub::publish("file-search", &FileResults::default());
    let (tx, rx) = channel::<String>();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(move || worker(rx));
}

fn worker(rx: Receiver<String>) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let mut index: Option<index::Session> = None;
    let mut last_published = FileResults::default();
    while let Ok(mut query) = rx.recv() {
        // Only the latest: what was typed meanwhile replaces it.
        while let Ok(newer) = rx.try_recv() {
            query = newer;
        }
        if query.chars().count() < 2 {
            let empty = FileResults { query, ..Default::default() };
            if last_published != empty {
                hub::publish("file-search", &empty);
                last_published = empty;
            }
            continue;
        }
        let started = Instant::now();
        let (source, found) = match everything::search(&query) {
            Some(r) => ("everything", r),
            None => {
                if index.is_none() {
                    index = index::Session::open().map_err(|e| log::warn!("file search: Windows index: {e}")).ok();
                }
                let r = match index.as_ref() {
                    Some(s) => s.search(&query),
                    None => Err("no index".into()),
                };
                if r.is_err() {
                    // A broken session is opened again next time.
                    index = None;
                }
                ("windows", r)
            }
        };
        let hits = match found {
            Ok(h) => rank(&query, h),
            Err(e) => {
                log::warn!("file search ({source}): {e}");
                Vec::new()
            }
        };
        log::debug!("file search ({source}): {} hits for {query:?} in {} ms", hits.len(), started.elapsed().as_millis());
        let next = FileResults { query, hits, source: source.into() };
        if last_published != next {
            hub::publish("file-search", &next);
            last_published = next;
        }
    }
}

// ---------- ranking ----------

/// A place nobody launches from.
fn noise(path: &str) -> bool {
    let lower = path.to_lowercase();
    if lower.starts_with(r"c:\windows\") || lower.starts_with(r"c:\$recycle.bin") {
        return true;
    }
    lower.split('\\').any(|part| part == "appdata" || part == "node_modules" || part == "$recycle.bin" || (part.starts_with('.') && part.len() > 1))
}

/// How well `name` matches every pre-lowercased word of `words`: 0 the whole name
/// (without its extension), 1 its start, 2 a word's start, 3 anywhere; None if a word
/// is missing.
fn match_class_words(name: &str, words: &[&str]) -> Option<u8> {
    let name = name.to_lowercase();
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
    let mut worst = 0;
    for (i, w) in words.iter().enumerate() {
        let at = name.find(*w)?;
        let class = if words.len() == 1 && (stem == *w || name == *w) {
            0
        } else if at == 0 && i == 0 {
            1
        } else if name[..at].ends_with(|c: char| !c.is_alphanumeric()) {
            2
        } else {
            3
        };
        worst = worst.max(class);
    }
    Some(worst)
}

#[cfg(test)]
fn match_class(name: &str, query: &str) -> Option<u8> {
    let q_lower = query.to_lowercase();
    let words: Vec<&str> = q_lower.split_whitespace().collect();
    match_class_words(name, &words)
}

fn rank(query: &str, hits: Vec<FileHit>) -> Vec<FileHit> {
    let q_lower = query.to_lowercase();
    let words: Vec<&str> = q_lower.split_whitespace().collect();
    let mut scored: Vec<(u8, FileHit)> = hits.into_iter().filter(|h| !noise(&h.path)).filter_map(|h| match_class_words(&h.name, &words).map(|c| (c, h))).collect();
    scored.sort_by(|(ca, a), (cb, b)| ca.cmp(cb).then(b.modified.cmp(&a.modified)).then(a.name.len().cmp(&b.name.len())));
    scored.into_iter().map(|(_, h)| h).take(LIMIT).collect()
}

fn hit(path: String, folder: bool, modified: u64) -> FileHit {
    let name = path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(&path).to_string();
    FileHit { name, path, folder, modified }
}

// ---------- Windows' search index ----------

mod index {
    use super::{hit, FileHit, CANDIDATES};
    use std::mem::ManuallyDrop;
    use windows::core::{w, Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::Search::{
        IAccessor, ICommandText, IDBCreateCommand, IDBCreateSession, IDBInitialize, IDataInitialize, IRowset, DBACCESSOR_ROWDATA, DBBINDING,
        DBMEMOWNER_CLIENTOWNED, DBPARAMIO_NOTPARAM, DBPART_LENGTH, DBPART_STATUS, DBPART_VALUE, DBTYPE_WSTR, HACCESSOR, MSDAINITIALIZE,
    };

    /// The default command dialect (`DBGUID_DEFAULT`, oledb.h).
    const DBGUID_DEFAULT: windows::core::GUID = windows::core::GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);
    /// Each column's place in the row buffer: status, length, then the text.
    const PATH_CHARS: usize = 520;
    const TYPE_CHARS: usize = 64;
    const PATH_AT: usize = 0;
    const TYPE_AT: usize = 16 + PATH_CHARS * 2;
    const ROW_BYTES: usize = TYPE_AT + 16 + TYPE_CHARS * 2;

    pub struct Session {
        commands: IDBCreateCommand,
    }

    /// A LIKE pattern's text: quotes doubled, wildcards taken literally.
    pub(super) fn like(word: &str) -> String {
        word.replace('\'', "''").replace('[', "[[]").replace('%', "[%]").replace('_', "[_]")
    }

    pub(super) fn sql(query: &str) -> String {
        let words: Vec<String> = query.split_whitespace().map(|w| format!("System.FileName LIKE '%{}%'", like(w))).collect();
        format!(
            "SELECT TOP {CANDIDATES} System.ItemPathDisplay, System.ItemType FROM SYSTEMINDEX WHERE SCOPE='file:' AND {} ORDER BY System.DateModified DESC",
            words.join(" AND ")
        )
    }

    fn binding(ordinal: usize, at: usize, chars: usize) -> DBBINDING {
        DBBINDING {
            iOrdinal: ordinal,
            obValue: at + 16,
            obLength: at + 8,
            obStatus: at,
            pTypeInfo: ManuallyDrop::new(None),
            pObject: std::ptr::null_mut(),
            pBindExt: std::ptr::null_mut(),
            dwPart: (DBPART_VALUE.0 | DBPART_LENGTH.0 | DBPART_STATUS.0) as u32,
            dwMemOwner: DBMEMOWNER_CLIENTOWNED.0 as u32,
            eParamIO: DBPARAMIO_NOTPARAM.0 as u32,
            cbMaxLen: chars * 2,
            dwFlags: 0,
            wType: DBTYPE_WSTR.0 as u16,
            bPrecision: 0,
            bScale: 0,
        }
    }

    /// A column's text out of a row (status 0 is OK; the length is in bytes).
    fn text(row: &[u8], at: usize, chars: usize) -> Option<String> {
        let status = u32::from_le_bytes(row[at..at + 4].try_into().ok()?);
        if status != 0 {
            return None;
        }
        let bytes = usize::from_le_bytes(row[at + 8..at + 16].try_into().ok()?).min(chars * 2 - 2);
        let units: Vec<u16> = row[at + 16..at + 16 + bytes].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        Some(String::from_utf16_lossy(&units))
    }

    impl Session {
        pub fn open() -> Result<Session, String> {
            unsafe {
                let init: IDataInitialize = CoCreateInstance(&MSDAINITIALIZE, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
                let mut source = None;
                init.GetDataSource(None, CLSCTX_INPROC_SERVER.0, w!("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';"), &IDBInitialize::IID, &mut source)
                    .map_err(|e| e.to_string())?;
                let db: IDBInitialize = source.ok_or("no data source")?.cast().map_err(|e| e.to_string())?;
                db.Initialize().map_err(|e| e.to_string())?;
                let sessions: IDBCreateSession = db.cast().map_err(|e| e.to_string())?;
                let session = sessions.CreateSession(None, &IDBCreateCommand::IID).map_err(|e| e.to_string())?;
                Ok(Session { commands: session.cast().map_err(|e| e.to_string())? })
            }
        }

        pub fn search(&self, query: &str) -> Result<Vec<FileHit>, String> {
            unsafe {
                let command: ICommandText = self.commands.CreateCommand(None, &ICommandText::IID).and_then(|c| c.cast()).map_err(|e| e.to_string())?;
                command.SetCommandText(&DBGUID_DEFAULT, &HSTRING::from(sql(query))).map_err(|e| e.to_string())?;
                let mut rows = None;
                command.Execute(None, &IRowset::IID, None, None, Some(&mut rows)).map_err(|e| e.to_string())?;
                let rowset: IRowset = rows.ok_or("no rows")?.cast().map_err(|e| e.to_string())?;
                let accessor: IAccessor = rowset.cast().map_err(|e| e.to_string())?;
                let bindings = [binding(1, PATH_AT, PATH_CHARS), binding(2, TYPE_AT, TYPE_CHARS)];
                let mut handle = HACCESSOR(0);
                accessor
                    .CreateAccessor(DBACCESSOR_ROWDATA.0 as u32, bindings.len(), bindings.as_ptr(), ROW_BYTES, &mut handle, None)
                    .map_err(|e| e.to_string())?;
                let mut out = Vec::new();
                let mut row = vec![0u8; ROW_BYTES];
                loop {
                    let mut hrows = [0usize; 32];
                    let mut list = hrows.as_mut_ptr();
                    let mut got = 0usize;
                    // The binding passes its slice's length as the row count; the vtable
                    // takes how many rows to fetch at once.
                    let hr = (Interface::vtable(&rowset).GetNextRows)(Interface::as_raw(&rowset), 0, 0, hrows.len() as isize, &mut got, &mut list);
                    for &h in &hrows[..got] {
                        if rowset.GetData(h, handle, row.as_mut_ptr().cast()).is_ok() {
                            if let Some(path) = text(&row, PATH_AT, PATH_CHARS) {
                                let folder = text(&row, TYPE_AT, TYPE_CHARS).is_some_and(|t| t.eq_ignore_ascii_case("Directory"));
                                // The query is newest first: count down.
                                out.push(hit(path, folder, (CANDIDATES - out.len()) as u64));
                            }
                        }
                    }
                    if got > 0 {
                        let _ = rowset.ReleaseRows(got, hrows.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut());
                    }
                    if hr.is_err() || got < hrows.len() {
                        break;
                    }
                }
                let _ = accessor.ReleaseAccessor(handle, None);
                Ok(out)
            }
        }
    }
}

// ---------- Everything ----------

mod everything {
    use super::{hit, FileHit, CANDIDATES};
    use std::cell::RefCell;
    use std::time::{Duration, Instant};
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, MsgWaitForMultipleObjects, PeekMessageW, RegisterClassW, SendMessageW, HWND_MESSAGE, MSG,
        PM_REMOVE, QS_ALLINPUT, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
    };

    /// `everything_ipc.h`: QUERY2 (wide), what to return, how to sort.
    const COPYDATA_QUERY2W: usize = 18;
    const REQUEST_FULL_PATH_AND_NAME: u32 = 0x4;
    const REQUEST_DATE_MODIFIED: u32 = 0x40;
    const SORT_NAME_ASCENDING: u32 = 1;
    const ITEM_FOLDER: u32 = 0x1;
    /// The reply's dwData, Vijver's own.
    const REPLY: u32 = 0x5649_4A56;

    thread_local! {
        static WINDOW: RefCell<Option<isize>> = const { RefCell::new(None) };
        static ANSWER: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_COPYDATA {
            let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            if cds.dwData == REPLY as usize && !cds.lpData.is_null() {
                let bytes = unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize) }.to_vec();
                ANSWER.with(|a| *a.borrow_mut() = Some(bytes));
                return LRESULT(1);
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// The window Everything sends its answers to: message-only, this thread's.
    fn reply_window() -> Option<HWND> {
        WINDOW.with(|w| {
            if let Some(h) = *w.borrow() {
                return Some(HWND(h as *mut _));
            }
            unsafe {
                let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("VijverEverythingReply"), ..Default::default() };
                RegisterClassW(&class);
                let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("VijverEverythingReply"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).ok()?;
                *w.borrow_mut() = Some(h.0 as isize);
                Some(h)
            }
        })
    }

    /// The query as Everything wants it: seven DWORDs, then the search text (wide,
    /// null-terminated).
    pub(super) fn query_bytes(reply: u32, search: &str) -> Vec<u8> {
        let mut b = Vec::new();
        for v in [reply, REPLY, 0, 0, CANDIDATES as u32, REQUEST_FULL_PATH_AND_NAME | REQUEST_DATE_MODIFIED, SORT_NAME_ASCENDING] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for u in search.encode_utf16().chain(std::iter::once(0)) {
            b.extend_from_slice(&u.to_le_bytes());
        }
        b
    }

    /// The hits out of a LIST2 answer: a five-DWORD header, then per item its flags and
    /// the offset of its data (the path's length in characters, the path and a null,
    /// then the FILETIME it was modified).
    pub(super) fn parse(list: &[u8]) -> Vec<FileHit> {
        let dword = |at: usize| list.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let Some(count) = dword(4) else { return Vec::new() };
        let mut out = Vec::new();
        for i in 0..count as usize {
            let item = 20 + i * 8;
            let (Some(flags), Some(data)) = (dword(item), dword(item + 4)) else { break };
            let data = data as usize;
            let Some(len) = dword(data) else { continue };
            let start = data + 4;
            let end = start + len as usize * 2;
            let Some(chars) = list.get(start..end) else { continue };
            let units: Vec<u16> = chars.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            let at = end + 2;
            let modified = list.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default())).unwrap_or(0);
            out.push(hit(String::from_utf16_lossy(&units), flags & ITEM_FOLDER != 0, modified));
        }
        out
    }

    /// Everything's answer, or None when it isn't running (or doesn't answer).
    pub fn search(query: &str) -> Option<Result<Vec<FileHit>, String>> {
        let everything = unsafe { FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION"), None) }.ok()?;
        let reply = reply_window()?;
        let bytes = query_bytes(reply.0 as usize as u32, query);
        let cds = COPYDATASTRUCT { dwData: COPYDATA_QUERY2W, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut _ };
        ANSWER.with(|a| *a.borrow_mut() = None);
        let ok = unsafe { SendMessageW(everything, WM_COPYDATA, Some(WPARAM(reply.0 as usize)), Some(LPARAM(&cds as *const _ as isize))) };
        if ok.0 == 0 {
            return Some(Err("Everything refused the query".into()));
        }
        // The answer comes as a message to the reply window: pump this thread's.
        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline {
            if let Some(list) = ANSWER.with(|a| a.borrow_mut().take()) {
                return Some(Ok(parse(&list)));
            }
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
            unsafe {
                MsgWaitForMultipleObjects(None, false, left.min(50), QS_ALLINPUT);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
        }
        Some(Err("Everything didn't answer".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_whole_names_then_starts_then_words() {
        let h = |p: &str, m: u64| hit(p.to_string(), false, m);
        let hits = vec![
            h(r"C:\Users\me\Documents\old roadmap notes.txt", 9),
            h(r"C:\Users\me\Documents\roadmap.md", 1),
            h(r"C:\Users\me\Documents\roadmapping.docx", 5),
            h(r"C:\Users\me\Documents\myroadmap.txt", 8),
            h(r"C:\Users\me\AppData\Local\roadmap.json", 9),
            h(r"C:\Users\me\.cache\roadmap", 9),
        ];
        let names: Vec<String> = rank("roadmap", hits).into_iter().map(|h| h.name).collect();
        assert_eq!(names, ["roadmap.md", "roadmapping.docx", "old roadmap notes.txt", "myroadmap.txt"]);
        // Every word must be in the name.
        assert_eq!(match_class("Quarterly report 2026.xlsx", "report 2026"), Some(2));
        assert_eq!(match_class("Quarterly report.xlsx", "report 2026"), None);
    }

    #[test]
    fn escapes_the_index_query() {
        assert_eq!(index::like("it's 50%_[x]"), "it''s 50[%][_][[]x]");
        assert!(index::sql("a b").contains("System.FileName LIKE '%a%' AND System.FileName LIKE '%b%'"));
    }

    #[test]
    fn reads_an_everything_answer() {
        // Header (totitems, numitems, offset, request flags, sort), two items, their data.
        let paths = [(r"C:\a\Report.pdf", 0u32, 7u64), (r"C:\b", 1, 3)];
        let mut data = Vec::new();
        let mut items = Vec::new();
        let base = 20 + paths.len() * 8;
        for (p, flags, modified) in paths {
            items.push((flags, (base + data.len()) as u32));
            let units: Vec<u16> = p.encode_utf16().collect();
            data.extend_from_slice(&(units.len() as u32).to_le_bytes());
            for u in units.iter().chain(&[0]) {
                data.extend_from_slice(&u.to_le_bytes());
            }
            data.extend_from_slice(&modified.to_le_bytes());
        }
        let mut list = Vec::new();
        for v in [2u32, 2, 0, 0x44, 1] {
            list.extend_from_slice(&v.to_le_bytes());
        }
        for (f, o) in items {
            list.extend_from_slice(&f.to_le_bytes());
            list.extend_from_slice(&o.to_le_bytes());
        }
        list.extend_from_slice(&data);
        let hits = everything::parse(&list);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].name.as_str(), hits[0].folder, hits[0].modified), ("Report.pdf", false, 7));
        assert_eq!((hits[1].path.as_str(), hits[1].folder), (r"C:\b", true));
        // The query: seven DWORDs, then the text and its null.
        let q = everything::query_bytes(42, "ab");
        assert_eq!(q.len(), 28 + 6);
        assert_eq!(&q[0..4], &42u32.to_le_bytes());
    }
}

#[cfg(test)]
impl FileHit {
    /// A hit for other modules' tests.
    pub fn for_test(path: &str, folder: bool) -> FileHit {
        hit(path.to_string(), folder, 0)
    }
}
