// SPDX-License-Identifier: Apache-2.0
using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

internal sealed partial class Maker {
    // A process can finish between HasExited and Kill. A failure to stop
    // a process that is still running must remain visible to the user.
    internal static string StopNode(Func<bool> hasExited, Action kill) {
        try {
            if(!hasExited())kill();
        } catch(InvalidOperationException) {
            return null;
        } catch(System.ComponentModel.Win32Exception ex) {
            try { if(hasExited())return null; }
            catch(InvalidOperationException){return null;}
            catch(System.ComponentModel.Win32Exception){return ex.Message;}
            return ex.Message;
        }
        return null;
    }

    void RunNode() {
        if(busy || querying)return;
        var dir=Path.Combine(output,"Node-4149868");
        var panel=new StackPanel{Margin=new Thickness(24)};
        var dialog=new Window{
            Title="GSZKR   /   Mainnet   /   0.4.8",Owner=win,Content=panel,
            WindowStartupLocation=WindowStartupLocation.CenterOwner,
            Background=win.Background,Foreground=win.Foreground,FontFamily=win.FontFamily,
            Width=674,SizeToContent=SizeToContent.Height,ResizeMode=ResizeMode.CanMinimize
        };
#if QA
        if(qaNode){dialog.ShowInTaskbar=false;dialog.Opacity=0;}
#endif
        panel.Children.Add(new TextBlock{Text=L("Узел доказательств","Proof node"),FontSize=26,FontWeight=FontWeights.SemiBold});
        var note=new TextBlock{Text=L(
            "M3 · Заголовки     M5 · Ядра     M5.1 · История ядер     M6 · Rangeproofs",
            "M3 · Headers     M5 · Kernels     M5.1 · Kernel history     M6 · Range proofs"),
            Margin=new Thickness(0,5,0,17),Foreground=Ink(quiet)};
        panel.Children.Add(note);
        var line=new TextBlock{FontSize=17,Foreground=Ink(lime),Text=L("Проверка комплекта…","Checking the kit…")};
        panel.Children.Add(line);
        var stat=new TextBlock{Margin=new Thickness(0,6,0,12),Foreground=Ink(quiet),TextWrapping=TextWrapping.Wrap};
        panel.Children.Add(stat);
        var peers=new TextBlock{Margin=new Thickness(0,0,0,10),Foreground=Ink(lime),Text=L("Поиск узлов GSZKR…","Finding GSZKR peers…")};
        panel.Children.Add(peers);
        var log=new TextBox{
            Background=Ink("#191F23"),Foreground=Ink(white),BorderBrush=Ink("#374249"),IsReadOnly=true,
            Height=228,Padding=new Thickness(10),TextWrapping=TextWrapping.Wrap,VerticalScrollBarVisibility=ScrollBarVisibility.Auto
        };
        panel.Children.Add(log);
        panel.Children.Add(new TextBlock{Margin=new Thickness(0,13,0,14),Foreground=Ink(quiet),TextWrapping=TextWrapping.Wrap,
            Text=publicNode?L("Публичный адрес объявляется в DHT. Для раздачи нужен доступный TCP 19451. Полученные комплекты сохраняются отдельно в папке узла.",
            "Your public address is announced on DHT. Sharing requires reachable TCP 19451. Downloads are saved separately in the node folder."):L("Автопоиск в локальной сети. Полученный комплект проверяется и сохраняется отдельно в папке узла. Закрытие окна остановит раздачу.",
            "Finding peers on your LAN. Downloads are verified and saved separately in the node folder. Closing this window stops sharing.")});
        var actions=new DockPanel{LastChildFill=false};
        panel.Children.Add(actions);
        var style=(Style)win.FindResource(typeof(Button));
        var stop=new Button{Style=style,Content=L("Остановить","Stop"),Background=Ink(lime),Foreground=Ink("#141A0D")};
        var files=new Button{Style=style,Content=L("Открыть папку","Open folder")};
        actions.Children.Add(stop);DockPanel.SetDock(files,Dock.Right);actions.Children.Add(files);
        var fetch=new Button{Style=style,Content=L("Получить от пира","Get from peer"),IsEnabled=false,Margin=new Thickness(10,0,0,0)};
        actions.Children.Add(fetch);
        var flow=new Flow();
        Process job=null;
        bool ended=false,receiving=false,available=false;
        fetch.Click+=(s,e)=>{
            if(job==null || receiving || ended || !available)return;
            try {
                receiving=true;fetch.IsEnabled=false;
                fetch.Content=L("Получаю…","Receiving…");
                job.StandardInput.WriteLine("receive");
                job.StandardInput.Flush();
            } catch(Exception){receiving=false;fetch.Content=L("Ошибка приёма","Receive failed");}
        };
        stop.Click+=(s,e)=>dialog.Close();
        files.Click+=(s,e)=>{Directory.CreateDirectory(dir);Process.Start(new ProcessStartInfo(dir){UseShellExecute=true});};
        dialog.Closed+=(s,e)=>{
            ended=true;
            if(job==null)return;
            var failure=StopNode(()=>job.HasExited,()=>job.Kill());
            if(failure!=null)MessageBox.Show(win,failure,L("Не удалось остановить узел","Could not stop node"));
        };
        string address="";
        Action<string> show=raw=>{
            if(ended || String.IsNullOrEmpty(raw))return;
            var v=raw.Split(new[]{'\t'},2);
            if(v.Length!=2)return;
            if(v[0]=="serving"){address=v[1].Substring(v[1].LastIndexOf(' ')+1);line.Text=v[1];}
            if(v[0]=="published")line.Text=v[1]+"   ·   "+address;
            if(v[0]=="peers"){
                peers.Text=v[1];
                available=!v[1].EndsWith(" 0");
                fetch.IsEnabled=available && !receiving;
            }
            if(v[0]=="discovery_retry" || v[0]=="local_only" || v[0]=="waiting_lan"){peers.Text=v[1];}
            if(v[0]=="receive_end"){
                receiving=false;fetch.IsEnabled=available;
                fetch.Content=L("Получить от пира","Get from peer");
            }
            if(v[0]=="target")stat.Text=v[1];
            if(log.Text.Length>20000)log.Text=log.Text.Substring(10000);
            log.AppendText(DateTime.Now.ToString("HH:mm:ss")+"    "+v[1]+Environment.NewLine);
            log.ScrollToEnd();
#if QA
            if(qaNode && v[0]=="serving"){
                dialog.Dispatcher.BeginInvoke(new Action(()=>{
                    panel.UpdateLayout();
                    var bmp=new System.Windows.Media.Imaging.RenderTargetBitmap((int)dialog.ActualWidth,(int)dialog.ActualHeight,96,96,System.Windows.Media.PixelFormats.Pbgra32);
                    var layer=new System.Windows.Media.DrawingVisual();
                    using(var gc=layer.RenderOpen()){
                        gc.DrawRectangle(win.Background,null,new Rect(0,0,bmp.PixelWidth,bmp.PixelHeight));
                        gc.DrawRectangle(new System.Windows.Media.VisualBrush(panel),null,new Rect(24,24,panel.ActualWidth,panel.ActualHeight));
                    }
                    bmp.Render(layer);
                    var png=new System.Windows.Media.Imaging.PngBitmapEncoder();
                    png.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(bmp));
                    using(var file=File.Create(capture+".png"))png.Save(file);
                    dialog.Close();
                }));
            }
#endif
        };
        dialog.Loaded+=async (s,e)=>{
            try{
                var file=await Task.Run(()=>flow.NodeWorker(cpu));
                if(ended)return;
                Directory.CreateDirectory(dir);
                string dev=Path.GetFileNameWithoutExtension(file);
                show("device\t"+(dev=="cuda"?"NVIDIA CUDA":"CPU")+"   ·   "+L("Сверяю доказательства","Verifying proofs"));
                var info=new ProcessStartInfo(file,"--node gui-"+(ru?"ru":"en")+" run "+dev+" \""+dir+"\" "+(publicNode?"internet":"lan")+" auto"){
                    WorkingDirectory=dir,UseShellExecute=false,CreateNoWindow=true,
                    RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true,StandardOutputEncoding=Encoding.UTF8
                };
#if QA
                if(qaNode)info.Arguments="--node gui-"+(ru?"ru":"en")+" serve 127.0.0.1:0";
#endif
                info.EnvironmentVariables["RAYON_NUM_THREADS"]=Math.Min(12,Environment.ProcessorCount).ToString();
                job=new Process{StartInfo=info};
                job.OutputDataReceived+=(o,r)=>{if(r.Data!=null)dialog.Dispatcher.BeginInvoke(show,r.Data);};
                job.ErrorDataReceived+=(o,r)=>{};
                job.Start();job.BeginOutputReadLine();job.BeginErrorReadLine();
                await Task.Run(()=>job.WaitForExit());
            }catch(Exception ex){show("error\t"+ex.Message);}
            finally{
                if(!ended){fetch.IsEnabled=false;line.Text=L("Узел остановлен","Node stopped");stop.Content=L("Закрыть","Close");}
                var finished=job;
                job=null;
                if(finished!=null)finished.Dispose();
                flow.ReleaseNode();
            }
        };
        dialog.ShowDialog();
    }
}
