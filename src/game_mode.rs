//! Игровой режим. Разрешены только перечисленные здесь приложения.
//! Обработчик никогда не закрывает процессы и не меняет сетевые настройки.
use std::{env,fs,io::{Read,Seek,SeekFrom},path::{Path,PathBuf},os::windows::process::CommandExt,
    process::Command,time::{Instant,Duration}};
use windows_sys::Win32::{Foundation::*,System::{
    Diagnostics::ToolHelp::*,Threading::*},
    UI::WindowsAndMessaging::*};

pub const SOTA:u32=1;
pub const WALL:u32=2;
pub const APPS:u32=8;
pub const CS:u32=32;
pub const BATTLEGROUNDS:u32=64;
pub const DEFAULT_FLAGS:u32=SOTA|WALL|APPS|REPORT|CS|BATTLEGROUNDS;
pub const REPORT:u32=16;

struct Owned(HANDLE);
impl Drop for Owned{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn name(data:&[u16])->String{
    String::from_utf16_lossy(&data[..data.iter().position(|&n|n==0).unwrap_or(data.len())])
}
fn process(pid:u32)->Option<(Owned,PathBuf)>{
    unsafe{
        let h=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid);
        if h.is_null(){return None;}
        let h=Owned(h);
        let mut buf=[0u16;2048];let mut len=buf.len() as u32;
        if QueryFullProcessImageNameW(h.0,0,buf.as_mut_ptr(),&mut len)==0{return None}
        Some((h,PathBuf::from(name(&buf[..len as usize]))))
    }
}
fn file(p:&Path)->String{p.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase()}
fn candidates()->Vec<(String,u32)>{
    let mut list=vec![];
    unsafe{
        let snap=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0);
        if snap==INVALID_HANDLE_VALUE{return list}
        let h=Owned(snap);
        let mut p=PROCESSENTRY32W{dwSize:std::mem::size_of::<PROCESSENTRY32W>() as u32,..Default::default()};
        let mut ok=Process32FirstW(h.0,&mut p);
        while ok!=0{
            let n=name(&p.szExeFile).to_ascii_lowercase();
            if matches!(n.as_str(),"wallpaper64.exe"|"wallpaper32.exe"){list.push((n,p.th32ProcessID))}
            ok=Process32NextW(h.0,&mut p);
        }
    }
    list
}
fn background(path:&Path,pid:u32,arg:&str)->bool{
    if !matches!(file(path).as_str(),"wallpaper32.exe"|"wallpaper64.exe")
        ||!path.parent().and_then(Path::file_name).is_some_and(|p|p.eq_ignore_ascii_case("wallpaper_engine"))
        || !process(pid).is_some_and(|(_,p)|p==path){return false}
    Command::new(path).args(["-control",arg]).creation_flags(0x08000000).spawn().is_ok()
}
fn tray_target(p:&Path,flags:u32)->bool{
    match file(p).as_str(){
        "sotavpn.exe"=>flags&SOTA!=0 && p.parent().is_some_and(|d|d.join("tray_manager_plugin.dll").is_file()),
        "chatgpt.exe"=>flags&APPS!=0,
        _=>false,
    }
}
struct Window{hwnd:HWND,pid:u32,path:PathBuf,was_max:bool}
impl Window{
    fn restore(&self){unsafe{
        let mut id=0;
        GetWindowThreadProcessId(self.hwnd,&mut id);
        if id==self.pid && IsWindowVisible(self.hwnd)==0 && process(id).is_some_and(|(_,p)|p==self.path){
            ShowWindowAsync(self.hwnd,if self.was_max{SW_SHOWMAXIMIZED}else{SW_SHOWNOACTIVATE});
        }
    }}
}
struct Windows{flags:u32,items:Vec<Window>}
unsafe extern "system" fn collect(hwnd:HWND,data:LPARAM)->i32{
    let state=&mut *(data as *mut Windows);
    if IsWindowVisible(hwnd)!=0 && GetWindow(hwnd,GW_OWNER).is_null() && GetWindowTextLengthW(hwnd)>0
       && GetWindowLongW(hwnd,GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW==0 {
        let mut pid=0;
        GetWindowThreadProcessId(hwnd,&mut pid);
        if let Some((_,p))=process(pid){
            if tray_target(&p,state.flags) && (IsIconic(hwnd)==0 || file(&p)=="sotavpn.exe"){
                let was_max=IsZoomed(hwnd)!=0;
                if ShowWindowAsync(hwnd,SW_HIDE)!=0{state.items.push(Window{hwnd,pid,path:p,was_max});}
            }
        }
    }
    1
}
#[derive(Default)]
pub struct Session {
    active:bool,
    windows:Vec<Window>,
    wallpaper:Option<(u32,PathBuf)>,
    pub status:String,
    last_check:Option<Instant>,
    pub report:String,
}
impl Drop for Session{fn drop(&mut self){self.release();}}
impl Session{
    pub fn release(&mut self){
        if let Some((id,p))=self.wallpaper.take(){background(&p,id,"play");}
        for window in self.windows.drain(..){window.restore();}
        self.status.clear();
    }
    pub fn update(&mut self,running:bool,flags:u32){
        if running!=self.active {
            self.active=running;
            self.release();
            if running{
                let mut win=Windows{flags,items:Vec::new()};
                if flags&(SOTA|APPS)!=0{unsafe{EnumWindows(Some(collect),&mut win as *mut Windows as isize);}}
                self.windows=win.items;
                let mut summary=vec![format!("Окон в трее — {}",self.windows.len())];
                for (n,id) in candidates(){
                    if flags&WALL!=0 && n.starts_with("wallpaper") && self.wallpaper.is_none(){
                        if let Some((_,p))=process(id){
                            if background(&p,id,"pause"){self.wallpaper=Some((id,p));summary.push("Пауза обоев".into());}
                        }
                    }
                }
                self.status=summary.join(" · ");
            }
            self.last_check=None;
        }
        if flags&REPORT!=0 && self.last_check.is_none_or(|t|t.elapsed()>=Duration::from_secs(if running{15}else{90})){
            self.report=report();
            self.last_check=Some(Instant::now());
        }
    }
}
fn count(s:&str,needle:&str)->u64{
    s.split_once(needle).and_then(|(_,v)|v.trim_start().split(|c:char|!c.is_ascii_digit()).next()?.parse::<u32>().ok()).unwrap_or_default() as u64
}
pub fn analyze(raw:&str)->Option<String>{
    // При задержке OBS пишет параметры энкодера до события Streaming Start.
    let stop=raw.rfind("==== Streaming Stop");
    let start=raw.rfind("==== Streaming Start")?;
    let prefix=&raw[..start];
    let pre=prefix.rsplit("==== Streaming Stop").next().unwrap_or("");
    let data=&raw[start..];
    let mut tunnel=false;let mut wifi=false;let mut lost=0u64;let mut render=0u64;let mut enc=0u64;let mut reconnects=0;
    for line in pre.lines().filter(|l|l.contains("Interface: ")).chain(data.lines()){
        let line=line.to_ascii_lowercase();
        if line.contains("interface: "){
            tunnel|=line.contains("tun")||line.contains("vpn");
            wifi|=line.contains("802.11")||line.contains("wi-fi")||line.contains("wireless");
        }
        lost+=count(&line,"dropped frames due to insufficient bandwidth/connection stalls:");
        enc+=count(&line,"skipped frames due to encoding lag:");
        render+=count(&line,"lagged frames due to rendering lag/stalls:");
        if line.contains("reconnecting in "){reconnects+=1;}
    }
    let mut s=format!("{} · переподключений {reconnects}\nПотеряно при отправке {lost} · рендер {render} · кодирование {enc}",
        if stop.is_some_and(|i|i>start){"Последний эфир"}else{"OBS · до итоговой статистики"});
    if tunnel&&wifi{s.push_str("\nВ журнале VPN и Wi-Fi. Не меняйте маршрут в эфире.");}
    if lost+reconnects>0{
        if tunnel{s.push_str("\nПри доступном прямом подключении исключите OBS из VPN.");}
        if wifi{s.push_str("\nПо возможности подключите Ethernet.");}
        if !wifi&&!tunnel{s.push_str("\nПроверьте канал отдачи и сервер трансляции.");}
    }
    if render>=60{s.push_str("\nРендер пропускает кадры. Остановите анимированные обои.");}
    if enc>=60{s.push_str("\nКодировщик пропускает кадры. Проверьте пресет NVENC.");}
    Some(s)
}
pub fn report()->String{
    let Some(root)=env::var_os("APPDATA") else{return "Нет папки OBS".into()};
    let mut paths=fs::read_dir(PathBuf::from(root).join("obs-studio/logs")).into_iter().flatten().flatten()
        .map(|x|x.path()).filter(|p|p.extension().is_some_and(|e|e=="txt")).collect::<Vec<_>>();
    paths.sort_unstable();
    for p in paths.iter().rev().take(6){
        let Ok(mut f)=fs::File::open(p) else{continue};
        if let Ok(m)=f.metadata(){let _=f.seek(SeekFrom::Start(m.len().saturating_sub(1024*1024)));}
        let mut b=Vec::new();
        if f.take(1024*1024).read_to_end(&mut b).is_ok(){
            if let Some(r)=analyze(&String::from_utf8_lossy(&b)){return format!("{} · {r}",p.file_stem().unwrap_or_default().to_string_lossy())}
        }
    }
    "В последних журналах OBS нет трансляций.".into()
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn allowlist(){
        for n in ["chrome.exe","discord.exe","spotify.exe","telegram.exe","firefox.exe","obs64.exe","obs-browser-page.exe","nvidia overlay.exe","node.exe"]{
            assert!(!tray_target(Path::new(n),u32::MAX));
        }
    }
    #[test]fn reports_last_stream_only(){
        let raw="==== Streaming Start\nReconnecting in 1\n==== Streaming Start\nInterface: sing-tun\nReconnecting in 2\nInterface: Wi-Fi\nNumber of dropped frames due to insufficient bandwidth/connection stalls: 663 (0.5%)\n==== Streaming Stop";
        let info=analyze(raw).unwrap();
        assert!(info.contains("отправке 663")&&info.contains("VPN и Wi-Fi")&&info.contains("переподключений 1"));
    }
}
