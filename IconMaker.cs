using System;
using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
class IconMaker {
 [STAThread]static void Main(){
 var visual=new DrawingVisual();
 using(var dc=visual.RenderOpen()){
 dc.DrawRoundedRectangle(new LinearGradientBrush(Color.FromRgb(130,255,214),Color.FromRgb(36,198,160),65),null,new Rect(4,4,248,248),64,64);
 var ink=new SolidColorBrush(Color.FromRgb(15,36,34));
 dc.DrawRoundedRectangle(ink,null,new Rect(103,54,50,148),9,9);
 dc.DrawRoundedRectangle(ink,null,new Rect(54,103,148,50),9,9);
 }
 var bmp=new RenderTargetBitmap(256,256,96,96,PixelFormats.Pbgra32);bmp.Render(visual);
 var enc=new PngBitmapEncoder();enc.Frames.Add(BitmapFrame.Create(bmp));
 using(var mem=new MemoryStream())using(var bw=new BinaryWriter(File.Create("EMS.ico"))){
 enc.Save(mem);bw.Write(new byte[]{0,0,1,0,1,0,0,0,0,0,1,0,32,0});bw.Write((int)mem.Length);bw.Write(22);bw.Write(mem.ToArray());
 }
 }
}

