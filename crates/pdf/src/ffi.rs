//! Die Funktionen von PDFium, die Pellucid benutzt. Abgeschrieben aus den Kopfdateien der festgelegten Version.
#![allow(non_snake_case, clippy::missing_transmute_annotations)]
use std::ffi::c_void;
use windows::{Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW}, core::{PCSTR, PCWSTR}};

pub type Ptr = *mut c_void;
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct RectF { pub left: f32, pub top: f32, pub right: f32, pub bottom: f32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct PointF { pub x: f32, pub y: f32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct SizeF { pub w: f32, pub h: f32 }
/// Links oben, rechts oben, links unten, rechts unten.
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct Quad(pub [PointF; 4]);
#[repr(C)] pub struct Config { pub version: i32, pub fonts: Ptr, pub isolate: Ptr, pub slot: u32 }
#[repr(C)] pub struct FileAccess { pub len: u32, pub read: unsafe extern "C" fn(Ptr, u32, *mut u8, u32) -> i32, pub param: Ptr }
#[repr(C)] pub struct FileAvail { pub version: i32, pub has: unsafe extern "C" fn(*mut FileAvail, usize, usize) -> i32, pub param: Ptr }
#[repr(C)] pub struct Hints { pub version: i32, pub add: unsafe extern "C" fn(*mut Hints, usize, usize) }
#[repr(C)] pub struct FileWrite { pub version: i32, pub write: unsafe extern "C" fn(*mut FileWrite, *const u8, u32) -> i32, pub param: Ptr }
#[repr(C)] pub struct Pause { pub version: i32, pub now: unsafe extern "C" fn(*mut Pause) -> i32, pub param: Ptr }

macro_rules! functions {
    ($($name:ident: fn($($arg:ty),*) $(-> $out:ty)?;)*) => {
        pub struct Pdfium { $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $out)?,)* }
        impl Pdfium {
            pub fn load(dll: &str) -> Option<&'static Pdfium> {
                let path: Vec<u16> = dll.encode_utf16().chain([0]).collect();
                unsafe {
                    let lib = LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
                    Some(Box::leak(Box::new(Pdfium { $($name: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(
                        GetProcAddress(lib, PCSTR(concat!(stringify!($name), "\0").as_ptr()))?),)* })))
                }
            }
        }
    };
}
functions! {
    FPDF_InitLibraryWithConfig: fn(Ptr);
    FPDF_LoadCustomDocument: fn(Ptr, *const i8) -> Ptr;
    FPDF_GetLastError: fn() -> u32;
    FPDF_CloseDocument: fn(Ptr);
    FPDF_GetPageCount: fn(Ptr) -> i32;
    FPDF_LoadPage: fn(Ptr, i32) -> Ptr;
    FPDF_ClosePage: fn(Ptr);
    FPDF_GetPageSizeByIndexF: fn(Ptr, i32, *mut SizeF) -> i32;
    FPDF_RenderPageBitmap_Start: fn(Ptr, Ptr, i32, i32, i32, i32, i32, i32, Ptr) -> i32;
    FPDF_RenderPage_Close: fn(Ptr);
    FPDFBitmap_CreateEx: fn(i32, i32, i32, Ptr, i32) -> Ptr;
    FPDFBitmap_FillRect: fn(Ptr, i32, i32, i32, i32, u32) -> i32;
    FPDFBitmap_Destroy: fn(Ptr);
    FPDFText_LoadPage: fn(Ptr) -> Ptr;
    FPDFText_ClosePage: fn(Ptr);
    FPDFText_CountChars: fn(Ptr) -> i32;
    FPDFText_GetUnicode: fn(Ptr, i32) -> u32;
    FPDFText_GetLooseCharBox: fn(Ptr, i32, *mut RectF) -> i32;
    FPDFText_CountRects: fn(Ptr, i32, i32) -> i32;
    FPDFText_GetRect: fn(Ptr, i32, *mut f64, *mut f64, *mut f64, *mut f64) -> i32;
    FPDFText_GetCharAngle: fn(Ptr, i32) -> f32;
    FPDF_PageToDevice: fn(Ptr, i32, i32, i32, i32, i32, f64, f64, *mut i32, *mut i32) -> i32;
    FPDF_DeviceToPage: fn(Ptr, i32, i32, i32, i32, i32, i32, i32, *mut f64, *mut f64) -> i32;
    FPDFBookmark_GetFirstChild: fn(Ptr, Ptr) -> Ptr;
    FPDFBookmark_GetNextSibling: fn(Ptr, Ptr) -> Ptr;
    FPDFBookmark_GetTitle: fn(Ptr, Ptr, u32) -> u32;
    FPDFBookmark_GetDest: fn(Ptr, Ptr) -> Ptr;
    FPDFBookmark_GetAction: fn(Ptr) -> Ptr;
    FPDFAction_GetType: fn(Ptr) -> u32;
    FPDFAction_GetDest: fn(Ptr, Ptr) -> Ptr;
    FPDFAction_GetURIPath: fn(Ptr, Ptr, Ptr, u32) -> u32;
    FPDFDest_GetDestPageIndex: fn(Ptr, Ptr) -> i32;
    FPDFDest_GetLocationInPage: fn(Ptr, *mut i32, *mut i32, *mut i32, *mut f32, *mut f32, *mut f32) -> i32;
    FPDFLink_Enumerate: fn(Ptr, *mut i32, *mut Ptr) -> i32;
    FPDFLink_GetAnnotRect: fn(Ptr, *mut RectF) -> i32;
    FPDFLink_GetDest: fn(Ptr, Ptr) -> Ptr;
    FPDFLink_GetAction: fn(Ptr) -> Ptr;
    FPDFLink_LoadWebLinks: fn(Ptr) -> Ptr;
    FPDFLink_CountWebLinks: fn(Ptr) -> i32;
    FPDFLink_GetURL: fn(Ptr, i32, *mut u16, i32) -> i32;
    FPDFLink_CountRects: fn(Ptr, i32) -> i32;
    FPDFLink_GetRect: fn(Ptr, i32, i32, *mut f64, *mut f64, *mut f64, *mut f64) -> i32;
    FPDFLink_CloseWebLinks: fn(Ptr);
    FPDF_GetMetaText: fn(Ptr, *const i8, Ptr, u32) -> u32;
    FPDF_GetSignatureCount: fn(Ptr) -> i32;
    FPDF_GetSignatureObject: fn(Ptr, i32) -> Ptr;
    FPDFSignatureObj_GetContents: fn(Ptr, Ptr, u32) -> u32;
    FPDF_GetFormType: fn(Ptr) -> i32;
    FPDFDOC_InitFormFillEnvironment: fn(Ptr, Ptr) -> Ptr;
    FPDFDOC_ExitFormFillEnvironment: fn(Ptr);
    FORM_OnAfterLoadPage: fn(Ptr, Ptr);
    FORM_OnBeforeClosePage: fn(Ptr, Ptr);
    FPDF_FFLDraw: fn(Ptr, Ptr, Ptr, i32, i32, i32, i32, i32, i32);
    FPDF_SetFormFieldHighlightAlpha: fn(Ptr, u8);
    FORM_SetFocusedAnnot: fn(Ptr, Ptr) -> i32;
    FORM_SelectAllText: fn(Ptr, Ptr) -> i32;
    FORM_ReplaceSelection: fn(Ptr, Ptr, *const u16);
    FORM_ForceToKillFocus: fn(Ptr) -> i32;
    FORM_OnMouseMove: fn(Ptr, Ptr, i32, f64, f64) -> i32;
    FORM_OnLButtonDown: fn(Ptr, Ptr, i32, f64, f64) -> i32;
    FORM_OnLButtonUp: fn(Ptr, Ptr, i32, f64, f64) -> i32;
    FORM_SetIndexSelected: fn(Ptr, Ptr, i32, i32) -> i32;
    FPDFPage_CreateAnnot: fn(Ptr, i32) -> Ptr;
    FPDFPage_GetAnnotCount: fn(Ptr) -> i32;
    FPDFPage_GetAnnot: fn(Ptr, i32) -> Ptr;
    FPDFPage_CloseAnnot: fn(Ptr);
    FPDFPage_RemoveAnnot: fn(Ptr, i32) -> i32;
    FPDFAnnot_GetSubtype: fn(Ptr) -> i32;
    FPDFAnnot_SetColor: fn(Ptr, i32, u32, u32, u32, u32) -> i32;
    FPDFAnnot_AppendAttachmentPoints: fn(Ptr, *mut Quad) -> i32;
    FPDFAnnot_SetRect: fn(Ptr, *mut RectF) -> i32;
    FPDFAnnot_GetRect: fn(Ptr, *mut RectF) -> i32;
    FPDFAnnot_AddInkStroke: fn(Ptr, *mut PointF, usize) -> i32;
    FPDFAnnot_SetBorder: fn(Ptr, f32, f32, f32) -> i32;
    FPDFAnnot_GetBorder: fn(Ptr, *mut f32, *mut f32, *mut f32) -> i32;
    FPDFAnnot_GetInkListCount: fn(Ptr) -> u32;
    FPDFAnnot_GetInkListPath: fn(Ptr, u32, *mut PointF, u32) -> u32;
    FPDFAnnot_RemoveInkList: fn(Ptr) -> i32;
    FPDFAnnot_SetStringValue: fn(Ptr, *const i8, *const u16) -> i32;
    FPDFAnnot_GetStringValue: fn(Ptr, *const i8, *mut u16, u32) -> u32;
    FPDFAnnot_SetFlags: fn(Ptr, i32) -> i32;
    FPDFAnnot_GetFlags: fn(Ptr) -> i32;
    FPDFAnnot_GetFormFieldType: fn(Ptr, Ptr) -> i32;
    FPDFAnnot_GetFormFieldFlags: fn(Ptr, Ptr) -> i32;
    FPDFAnnot_GetFormFieldName: fn(Ptr, Ptr, *mut u16, u32) -> u32;
    FPDFAnnot_GetFormFieldValue: fn(Ptr, Ptr, *mut u16, u32) -> u32;
    FPDFAnnot_GetFormFieldAlternateName: fn(Ptr, Ptr, *mut u16, u32) -> u32;
    FPDFAnnot_GetOptionCount: fn(Ptr, Ptr) -> i32;
    FPDFAnnot_GetOptionLabel: fn(Ptr, Ptr, i32, *mut u16, u32) -> u32;
    FPDFAnnot_IsOptionSelected: fn(Ptr, Ptr, i32) -> i32;
    FPDFAnnot_IsChecked: fn(Ptr, Ptr) -> i32;
    FPDFPage_GetRotation: fn(Ptr) -> i32;
    FPDFPage_SetRotation: fn(Ptr, i32);
    FPDF_MovePages: fn(Ptr, *mut i32, u32, i32) -> i32;
    FPDFPage_Delete: fn(Ptr, i32);
    FPDF_ImportPagesByIndex: fn(Ptr, Ptr, *mut i32, u32, i32) -> i32;
    FPDF_SaveAsCopy: fn(Ptr, Ptr, u32) -> i32;
    FPDFAvail_Create: fn(Ptr, Ptr) -> Ptr;
    FPDFAvail_Destroy: fn(Ptr);
    FPDFAvail_IsLinearized: fn(Ptr) -> i32;
    FPDFAvail_IsDocAvail: fn(Ptr, Ptr) -> i32;
    FPDFAvail_GetDocument: fn(Ptr, *const i8) -> Ptr;
    FPDFAvail_IsPageAvail: fn(Ptr, i32, Ptr) -> i32;
}
