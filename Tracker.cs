using System;
using System.IO;
using System.Linq;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Windows.Forms;
using System.Threading.Tasks;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Net.Http;
using System.Diagnostics;
using System.Collections.Generic;

class Detector { public Rectangle label;
 static Bitmap template=new Bitmap(typeof(Detector).Assembly.GetManifestResourceStream("phrase.png"));
 static byte[] pattern=Enumerable.Range(0,1504).Select(i=>template.GetPixel(i%94,i/94).G).ToArray();
 byte[] data=new byte[0]; int w;
 int Gray(int x,int y){return data[(y*w+x)*4+1];}
 bool Green(int x,int y){
 int p=(y*w+x)*4;return data[p+1]>115 && data[p+1]-data[p+2]>55 && data[p+1]-data[p]>15;
 }
 public byte[] Find(Bitmap b){
 w=b.Width; int h=b.Height;
 if(data.Length!=w*h*4)data=new byte[w*h*4];
 var bits=b.LockBits(new Rectangle(0,0,w,h),ImageLockMode.ReadOnly,PixelFormat.Format32bppArgb);
 Marshal.Copy(bits.Scan0,data,0,data.Length);b.UnlockBits(bits);
 double best=.54;int bx=0,by=0;double bs=0;
 for(int y=h-10;y>=10;y-=2)
 for(int x=2;x<w/2;x++){
 if(!Green(x,y)||Green(x-1,y))continue;
 double guess=(w/2-x)/174.0;
 if(guess<.62||guess>3.2||!Green(x+2,y)||!Green(x+(int)(12*guess),y)||Green(x+(int)(17*guess),y))continue;
 for(int k=-6;k<=6;k++){
 double s=guess+k*.01;
 int left=x+(int)Math.Round(22*s);
 if(left+140*s>=w)continue;
 for(int top=y-(int)(12*s);top<=y-(int)(1*s);top++){
 if(top<0||top+16*s>=h)continue;
 for(int dx=-2;dx<=2;dx++){
 double a=0,c=0,d=0,e=0,f=0;int n=0;
 for(int i=0;i<1504;i+=7){
 int u=pattern[i],v=Gray(left+dx+(int)Math.Round((i%94)*s),top+(int)Math.Round((i/94)*s));
 a+=u;c+=v;d+=u*u;e+=v*v;f+=u*v;n++;
 }
 if(e*n-c*c<400*n*n)continue;
 double score=(f*n-a*c)/Math.Sqrt((d*n-a*a)*(e*n-c*c));
 if(score>best){best=score;bx=left+dx;by=top;bs=s;}
 }
 }
 }
 }
 if(bs==0)return null;label=new Rectangle(bx,by,(int)(139*bs),(int)(16*bs));
 byte[] id=new byte[44*14];
 for(int i=0;i<id.Length;i++)id[i]=(byte)Gray(bx+(int)Math.Round((94+i%44)*bs),by+(int)Math.Round((1+i/44)*bs));
 return id;
 }
 byte[] last,pending;int misses;
 bool Same(byte[] a,byte[] b){
 if(a==null)return false;
 for(int x=0;x<44;x+=4){
 int diff=0;
 for(int y=0;y<14;y++)for(int j=x;j<x+4;j++)
 if((a[y*44+j]>145)!=(b[y*44+j]>145))diff++;
 if(diff>=10)return false;
 }return true;
 }
 public bool Event(byte[] id){
 if(id==null){pending=null;if(++misses>=4)last=null;return false;}
 misses=0;
 if(Same(last,id)){pending=null;return false;}
 if(last!=null&&!Same(pending,id)){pending=id;return false;}
 last=id;pending=null;return true;
 }
}
class Shift {
 public DateTime start=DateTime.Now;
 public string dir; public int count;
 public Shift(string root){
 dir=Path.Combine(root,start.ToString("yyyy-MM-dd_HH-mm-ss_fff")+"_"+Guid.NewGuid().ToString("N").Substring(0,5));
 Directory.CreateDirectory(dir);
 }
 public string Save(Bitmap frame){
 string file=Path.Combine(dir,(count+1).ToString("D4")+"_"+DateTime.Now.ToString("HH-mm-ss-fff")+".png");
 frame.Save(file,ImageFormat.Png);count++;return file;
 }
 public string Report(){
 string report="EMS • "+start.ToString("dd.MM.yyyy HH:mm:ss")+" — "+DateTime.Now.ToString("dd.MM.yyyy HH:mm:ss")+"\r\nТаблеток: "+count;
 string path=Path.Combine(dir,"Итог.txt");File.WriteAllText(path,report,Encoding.UTF8);return path;
 }
}
class Bot {
 public string token,chat;
 public volatile string status="выкл";
 HttpClient client=new HttpClient{Timeout=TimeSpan.FromSeconds(20)};
 Task tail=Task.FromResult(true);
 int failed,queued;
 public void Add(string path){
 if(token=="")return;
 File.WriteAllText(path+".pending",chat);
 status="…";System.Threading.Interlocked.Increment(ref queued);
 tail=tail.ContinueWith(async prev=>{
 for(int i=0;i<3;i++){
 try{
 bool png=path.EndsWith(".png");
 using(var form=new MultipartFormDataContent()){
 form.Add(new StringContent(chat),"chat_id");
 if(png)form.Add(new ByteArrayContent(File.ReadAllBytes(path)),"document",Path.GetFileName(path));
 else form.Add(new StringContent(File.ReadAllText(path)),"text");
 using(var res=await client.PostAsync("https://api.telegram.org/bot"+token+(png?"/sendDocument":"/sendMessage"),form)){
 if(res.IsSuccessStatusCode){
 try{File.Delete(path+".pending");}catch{failed++;}
 status=System.Threading.Interlocked.Decrement(ref queued)>0?"…":failed>0?"!":"✓";return;
 }
 }
 }
 }catch{}
 status="!";if(i<2)await Task.Delay(2000*(i+1));
 }
 failed++;System.Threading.Interlocked.Decrement(ref queued);status="!";
 },TaskScheduler.Default).Unwrap();
 }
 public Task Finish(){return Task.WhenAny(tail,Task.Delay(12000));}
}
partial class Tracker{
 [DllImport("user32.dll")]static extern bool SetProcessDPIAware();
 [DllImport("user32.dll")]static extern bool RegisterHotKey(IntPtr hwnd,int id,uint mods,int key);
 [DllImport("user32.dll")]static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
 [DllImport("user32.dll")]static extern bool GetWindowRect(IntPtr h,out RECT r);
 struct RECT{public int Left,Top,Right,Bottom;}
 static string home=GetHome();
 static string GetHome(){
 string root=Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
 string legacy=Path.Combine(root,"UMS Tracker");
 string current=Path.Combine(root,"EMS Tracker");
 return Directory.Exists(legacy) && !Directory.Exists(current)?legacy:current;
 }
 static Bot bot=new Bot();
 Shift shift;Detector detector=new Detector();
 DateTime plus=DateTime.MinValue; void Scan(){
 IntPtr h=GetForegroundWindow();int pid;GetWindowThreadProcessId(h,out pid);
 string name;using(var proc=Process.GetProcessById(pid))name=proc.ProcessName.ToLowerInvariant();
 RECT r;var screen=Screen.FromHandle(h).Bounds;
 warning="Жду";
 if(!(name.StartsWith("gta5")||name.Contains("majestic")||name=="ragemp_v")||!GetWindowRect(h,out r)||r.Left>screen.Left+3||r.Top>screen.Top+3||r.Right<screen.Right-3||r.Bottom<screen.Bottom-3)return;
 Position(screen);warning="";
 int w=Math.Min(screen.Width,(int)(screen.Height*.66)),height=screen.Height/4;
 var pos=new Point(screen.Left+(screen.Width-w)/2,screen.Bottom-height);
 using(var b=new Bitmap(w,height)){
 using(var g=Graphics.FromImage(b))g.CopyFromScreen(pos,Point.Empty,b.Size);
 var match=detector.Find(b);if(match==null){detector.Event(null);return;}
 if(!detector.Event(match)||GetForegroundWindow()!=h)return;
 using(var full=new Bitmap(screen.Width,screen.Height)){
 using(var g=Graphics.FromImage(full)){g.CopyFromScreen(screen.Location,Point.Empty,screen.Size);g.DrawImageUnscaled(b,pos.X-screen.Left,pos.Y-screen.Top);}
 if(GetForegroundWindow()!=h)return;
 bot.Add(shift.Save(full));plus=DateTime.Now;
 }
 }
 }
 [STAThread]static int Main(string[] args){
 try{
 SetProcessDPIAware();Application.EnableVisualStyles();
 if(args.Length==2&&args[0]=="--test"){Test(args[1]);Check();return 0;}
 bool first;using(var mutex=new System.Threading.Mutex(true,"UMSTrackerLocal",out first)){if(!first){MessageBox.Show("EMS Tracker уже запущен.");return 0;}Run();}return 0;
 }catch(Exception ex){if(args.Length==2)File.WriteAllText("error.log",ex.ToString());else MessageBox.Show(ex.Message);return 1;}
 }
 static void Test(string file){
 var d=new Detector();var a=new Shift("tests");var b=new Shift("tests");
 using(var pic=new Bitmap(file)){
 var area=new Rectangle(567,762,669,253);
 using(var crop=pic.Clone(area,PixelFormat.Format32bppArgb)){
 var id=d.Find(crop);
 if(id==null||!d.Event(id)||d.Event(id)||a.dir==b.dir)throw new Exception("sample");
 a.Save(pic);
 foreach(int width in new[]{712,803,949,1424})using(var scaled=new Bitmap(crop,width,(int)Math.Round(width*253.0/669)))if(d.Find(scaled)==null)throw new Exception("scale "+width);
 using(var g=Graphics.FromImage(crop))g.DrawImage(pic,new Rectangle(278,187,8,13),new Rectangle(853,284+665,8,13),GraphicsUnit.Pixel);
 var changed=d.Find(crop);
 if(d.Event(changed)||!d.Event(changed)||d.Event(changed))throw new Exception("id");
 using(var g=Graphics.FromImage(crop))g.FillRectangle(Brushes.Black,183,187,79,14);
 if(d.Find(crop)!=null)throw new Exception("negative");
 for(int i=0;i<4;i++)d.Event(null);
 if(!d.Event(id)||!File.ReadAllText(a.Report()).Contains("Таблеток: 1")||b.count!=0)throw new Exception("report");
 }
 }
 }
}







