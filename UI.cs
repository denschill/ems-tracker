using System;
using System.Linq;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Interop;
using System.Windows.Threading;
using System.Diagnostics;
using System.Text;
using System.Security.Cryptography;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Collections.Generic;

partial class Tracker {
 Window menu,hud;
 string active,cfg;
 bool details; static bool testing;
 T M<T>(string key) where T:class{return menu.FindName(key) as T;}
 TextBlock H(string key){return (TextBlock)hud.FindName(key);}
 static Window Load(string key){
 using(var s=typeof(Tracker).Assembly.GetManifestResourceStream(key+".xaml"))
 return (Window)System.Windows.Markup.XamlReader.Load(s);
 }
 void Click(string name,Action action){M<Button>(name).Click+=(s,e)=>{try{action();}catch(Exception ex){MessageBox.Show(ex.Message,"EMS");}};}
 string[] Dirs(){return Directory.GetDirectories(home).Where(p=>System.Text.RegularExpressions.Regex.IsMatch(Path.GetFileName(p),@"^\d{4}-\d\d-\d\d_\d\d-\d\d-\d\d")).OrderByDescending(x=>x).ToArray();}
 string[] Shots(string dir){return Directory.GetFiles(dir,"*.png").OrderBy(x=>x).ToArray();}
 DateTime Date(string dir){return DateTime.ParseExact(Path.GetFileName(dir).Substring(0,19),"yyyy-MM-dd_HH-mm-ss",System.Globalization.CultureInfo.InvariantCulture);}
 void Page(string name){
 foreach(var n in new[]{"main","journal","prefs"})M<FrameworkElement>(n).Visibility=n==name?Visibility.Visible:Visibility.Collapsed;
 M<Button>("back").Visibility=name=="main"?Visibility.Collapsed:Visibility.Visible;
 M<TextBlock>("status").Visibility=name=="main"?Visibility.Visible:Visibility.Collapsed;
 active=home;details=false;
 }
 void Home(){
 Page("main");var dirs=Dirs();
 M<TextBlock>("total").Text=dirs.Length.ToString();
 M<TextBlock>("pills").Text=dirs.Sum(p=>Shots(p).Length).ToString();
 M<TextBlock>("recent").Text=dirs.Length==0?"—":Date(dirs[0]).ToString("dd.MM.yyyy");
 M<TextBlock>("status").Text=(bot.token==""?"Локально":"Telegram включён")+"     •     Завершить смену   Ctrl + Shift + F10";
 }
 StackPanel Rows(string heading){
 Page("journal");M<TextBlock>("heading").Text=heading;
 var list=M<StackPanel>("rows");list.Children.Clear();M<ScrollViewer>("scroll").ScrollToTop();return list;
 }
 Button Row(StackPanel rows,object content,Action open){
 var btn=new Button{Content=content,Margin=new Thickness(0,0,7,8),HorizontalContentAlignment=HorizontalAlignment.Left};
 btn.Click+=(s,e)=>{try{open();}catch(Exception ex){MessageBox.Show(ex.Message);}};rows.Children.Add(btn);return btn;
 }
 void History(){
 var rows=Rows("История смен");
 foreach(var dir in Dirs()){
 string report=Path.Combine(dir,"Итог.txt");
 string end=File.Exists(report)?File.GetLastWriteTime(report).ToString("HH:mm:ss"):"нет итога";
 Row(rows,Date(dir).ToString("dd.MM.yyyy      HH:mm:ss")+" — "+end+"       •       Таблеток: "+Shots(dir).Length,()=>Details(dir));
 }
 if(rows.Children.Count==0)rows.Children.Add(new TextBlock{Text="Здесь появится ваша первая смена."});
 }
 async void Details(string dir){
 var files=Shots(dir);
 var rows=Rows(Date(dir).ToString("dd.MM.yyyy   HH:mm")+"    •    Таблеток: "+files.Length);
 active=dir;details=true;
 if(files.Length==0)rows.Children.Add(new TextBlock{Text="В этой смене нет снимков."});
 foreach(var file in files){
 var line=new StackPanel{Orientation=Orientation.Horizontal};
 var time=Path.GetFileNameWithoutExtension(file).Split('_').Last();
 line.Children.Add(new TextBlock{Text=time.Length>=8?time.Substring(0,8).Replace('-',':'):time,VerticalAlignment=VerticalAlignment.Center,Width=83});
 var img=new Image{Height=30,Width=216,HorizontalAlignment=HorizontalAlignment.Left,Stretch=Stretch.Uniform};
 line.Children.Add(img);line.Children.Add(new TextBlock{Text="   ↗",VerticalAlignment=VerticalAlignment.Center});
 var group=new DockPanel();var copy=new Button{Content="Копировать",ToolTip="Скопировать полный снимок",Padding=new Thickness(12,8,12,8),Foreground=Brushes.Aquamarine,Margin=new Thickness(0,0,4,8)};
 DockPanel.SetDock(copy,Dock.Right);group.Children.Add(copy);
 copy.Click+=(s,e)=>{try{using(var stream=File.OpenRead(file)){Clipboard.SetImage(BitmapFrame.Create(stream,BitmapCreateOptions.None,BitmapCacheOption.OnLoad));}copy.Content="Скопировано";}catch(Exception ex){MessageBox.Show(ex.Message);}};
 var open=Row(rows,line,()=>Process.Start(file));rows.Children.Remove(open);group.Children.Add(open);rows.Children.Add(group);
 try{img.Source=await Task.Run(()=>Preview(file));}catch{}
 if(active!=dir)return;
 }
 }
 static BitmapSource Preview(string file){
 using(var pic=new System.Drawing.Bitmap(file)){
 int w=Math.Min(pic.Width,(int)(pic.Height*.66)),h=pic.Height/4;
 using(var b=pic.Clone(new System.Drawing.Rectangle((pic.Width-w)/2,pic.Height-h,w,h),System.Drawing.Imaging.PixelFormat.Format32bppArgb)){
 var detector=new Detector();
 var r=detector.Find(b)!=null?detector.label:new System.Drawing.Rectangle(0,0,w,h);
 using(var crop=b.Clone(r,b.PixelFormat))using(var ms=new MemoryStream()){
 crop.Save(ms,System.Drawing.Imaging.ImageFormat.Png);ms.Position=0;
 var src=BitmapFrame.Create(ms,BitmapCreateOptions.None,BitmapCacheOption.OnLoad);src.Freeze();return src;
 }
 }
 }
 }
 void Init(){
 Directory.CreateDirectory(home);cfg=Path.Combine(home,"settings.bin");
 menu=Load("Menu");hud=Load("Hud");bot.token=bot.chat="";
 if(!testing&&File.Exists(cfg))try{
 var pair=Encoding.UTF8.GetString(ProtectedData.Unprotect(File.ReadAllBytes(cfg),null,DataProtectionScope.CurrentUser)).Split('\n');
 bot.token=pair[0];bot.chat=pair[1];
 }catch{bot.token=bot.chat="";}
 menu.MouseLeftButtonDown+=(s,e)=>{if(e.GetPosition(menu).Y<88)menu.DragMove();};
 Click("min",()=>menu.WindowState=WindowState.Minimized);
 Click("close",()=>menu.Close());
 Click("folder",()=>Process.Start(active));
 Click("history",History);
 Click("back",()=>{if(details)History();else Home();});
 Click("settings",()=>{Page("prefs");M<PasswordBox>("token").Password=bot.token;M<TextBox>("chat").Text=bot.chat;});
 Click("save",()=>{
 string t=M<PasswordBox>("token").Password.Trim(),c=M<TextBox>("chat").Text.Trim();long id;
 if(!(t==""&&c==""||System.Text.RegularExpressions.Regex.IsMatch(t,@"^\d+:[\w-]+$")&&long.TryParse(c,out id)))throw new Exception("Проверьте токен и числовой Chat ID.");
 File.WriteAllBytes(cfg,ProtectedData.Protect(Encoding.UTF8.GetBytes(t+"\n"+c),null,DataProtectionScope.CurrentUser));
 bot.token=t;bot.chat=c;Home();});
 Click("start",Start);Home();if(!testing)menu.Loaded+=(s,e)=>CheckUpdates();
 }
 [DllImport("user32.dll")]static extern int GetWindowLong(IntPtr h,int n);
 [DllImport("user32.dll")]static extern int SetWindowLong(IntPtr h,int n,int v);
 DispatcherTimer timer=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(200)};
 bool ending;string warning="";
 void Position(System.Drawing.Rectangle screen){
 double scale=PresentationSource.FromVisual(hud).CompositionTarget.TransformToDevice.M11;
 hud.Left=(screen.Left+screen.Width/2)/scale-hud.Width/2;hud.Top=screen.Top/scale;
 }
 void Start(){
 var handle=new WindowInteropHelper(hud).EnsureHandle();
 if(!RegisterHotKey(handle,1,6,121))throw new Exception("Ctrl + Shift + F10 уже занято.");
 HwndSource.FromHwnd(handle).AddHook(Hook);
 SetWindowLong(handle,-20,GetWindowLong(handle,-20)|0x08000020);
 shift=new Shift(home);
 if(bot.token!="")foreach(string p in Directory.GetFiles(home,"*.pending",SearchOption.AllDirectories))
 if(File.ReadAllText(p)==bot.chat&&File.Exists(p.Substring(0,p.Length-8)))bot.Add(p.Substring(0,p.Length-8));
 menu.Hide();hud.Show();Position(System.Windows.Forms.Screen.PrimaryScreen.Bounds);
 timer.Tick+=(s,e)=>{try{Scan();}catch{warning="Сбой";}Update();};
 Update();timer.Start();
 }
 IntPtr Hook(IntPtr hwnd,int msg,IntPtr wp,IntPtr lp,ref bool handled){
 if(msg==786){handled=true;End();}return IntPtr.Zero;
 }
 void Update(){
 int n=shift.count;
 H("count").Text=n+((n%100>=11&&n%100<=14)?" таблеток":n%10==1?" таблетка":n%10>=2&&n%10<=4?" таблетки":" таблеток");
 H("clock").Text=warning=="Сбой"?"Сбой":(DateTime.Now-shift.start).ToString(@"hh\:mm\:ss");
 H("telegram").Text=bot.status=="выкл"?"–":bot.status;
 if((DateTime.Now-plus).TotalMilliseconds<190){
 plus=DateTime.MinValue;
 var p=H("plus");var move=new TranslateTransform();p.RenderTransform=move;
 var duration=new Duration(TimeSpan.FromSeconds(1));
 move.BeginAnimation(TranslateTransform.YProperty,new System.Windows.Media.Animation.DoubleAnimation(0,-28,duration));
 p.BeginAnimation(UIElement.OpacityProperty,new System.Windows.Media.Animation.DoubleAnimation(1,0,duration));
 }
 }
 async void End(){
 if(ending)return;ending=true;timer.Stop();H("clock").Text="Итог…";
 try{bot.Add(shift.Report());await Task.Yield();await bot.Finish();}catch(Exception e){MessageBox.Show(e.Message);}
 Application.Current.Shutdown();
 }
 static void Render(Window window,string file){
 var root=(FrameworkElement)window.Content;root.Measure(new Size(window.Width,window.Height));root.Arrange(new Rect(0,0,window.Width,window.Height));root.UpdateLayout();
 var bmp=new RenderTargetBitmap((int)window.Width,(int)window.Height,96,96,PixelFormats.Pbgra32);
 bmp.Render(root);var encoder=new PngBitmapEncoder();encoder.Frames.Add(BitmapFrame.Create(bmp));
 using(var s=File.Create(file+".png"))encoder.Save(s);
 }
 static void Check(){
 if(Newer(Current)||!Newer("v1.0.0")||!Newer("v1.1.0-beta"))throw new Exception("versions");testing=true;var app=new Application{ShutdownMode=ShutdownMode.OnExplicitShutdown};home=Path.GetFullPath("tests");var tracker=new Tracker();tracker.Init();
 tracker.H("count").Text="27 таблеток";tracker.H("clock").Text="01:12:34";Render(tracker.menu,"menu-preview");Render(tracker.hud,"hud-preview");
 tracker.History();Render(tracker.menu,"list-preview");
 var dir=tracker.Dirs().First(x=>tracker.Shots(x).Length>0);
 var thumb=Preview(tracker.Shots(dir)[0]);if(thumb.PixelWidth<120)throw new Exception("preview");tracker.Details(dir);((Image)((StackPanel)((Button)((DockPanel)tracker.M<StackPanel>("rows").Children[0]).Children[1]).Content).Children[1]).Source=thumb; Render(tracker.menu,"details-preview");tracker.menu.Opacity=0;tracker.hud.Opacity=0;tracker.menu.Show();tracker.Start();tracker.timer.Stop();if((GetWindowLong(new WindowInteropHelper(tracker.hud).Handle,-20)&32)==0)throw new Exception("Click-through");tracker.shift.Report();tracker.hud.Close();tracker.menu.Close();
 }
 static void Run(){
 var app=new Application();var tracker=new Tracker();tracker.Init();app.ShutdownMode=ShutdownMode.OnMainWindowClose;app.Run(tracker.menu);
 }
}






