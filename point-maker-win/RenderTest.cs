// SPDX-License-Identifier: Apache-2.0
#if QA
using System;
using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

internal sealed partial class Maker {
    string capture;
    bool qaNode;
    int Test(Application app,string[] args) {
        capture=args[1];
        ru=args[2]=="ru";
        Online.IsChecked=args[3]=="live" || args[3]=="start" || args[3]=="genesis" || args[3]=="scratch";
        if(args[3]=="genesis" || args[3]=="scratch")SetMode(true);
        if(args[3]=="cancel")cpu=true;
        if(args[3]=="pair" || args[3]=="audit" || args[3]=="audit-pair")Scope(2);
        if(args[3]=="kernels")Scope(1);
        output=Path.GetFullPath(capture+"-points");
        app.ShutdownMode=ShutdownMode.OnExplicitShutdown;
        app.Dispatcher.BeginInvoke(new Action(() => {
            if(args[3]=="node"){
                qaNode=true;cpu=true;
                win.Opacity=0;win.ShowInTaskbar=false;win.Show();
                var deadline=new System.Windows.Threading.DispatcherTimer();
                deadline.Interval=TimeSpan.FromSeconds(25);
                deadline.Tick+=(s,e)=>app.Shutdown(2);
                deadline.Start();
                B("Share").RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
                deadline.Stop();
                app.Shutdown(File.Exists(capture+".png")?0:1);return;
            }
            if(args[3]=="height"){
                Scope(2);Lookup();
                var ready=new System.Windows.Threading.DispatcherTimer();
                ready.Interval=TimeSpan.FromMilliseconds(100);
                ready.Tick+=(s,e)=>{if(!querying){
                    ready.Stop();
                    if(network==0 || Target!=network-5100)throw new InvalidDataException("height");
                    Capture();
                }};
                ready.Start();return;
            }
            if(args[3]=="audit-pair" || args[3]=="audit-headers"){Begin(true);return;}
            if (args[3]=="events") {
                var decoder=new System.Web.Script.Serialization.JavaScriptSerializer();
                var log=decoder.Deserialize<System.Collections.Generic.Dictionary<string,object>[]>(File.ReadAllText(args[4]));
                foreach(var row in log)events[Flow.V(row,"event")]=row;
                string selected=V("begin","scope");
                scope=selected=="kernels"?1:selected=="headers+kernels"?2:0;
                Online.IsChecked=scope!=1;
                flow=new Flow{Saved=Path.GetFileName(V("saved","file"))};
                code=Int32.Parse(V("finish","code"));
                if(!Has("node_successor")||code!=0||!Has("headers"))throw new InvalidDataException();
                Render();
                if(!T("Peer").Text.Contains(V("headers","peer"))||T("Bytes").Text.Length<5)throw new InvalidDataException();
                Capture();
            }
            else if (args[3]=="pair" || args[3]=="kernels" || args[3]=="start" || args[3]=="genesis") { Render(); Capture(); }
            else {
                if(args.Length==5)Select(args[4]);
                Begin();
                if (args[3]=="cancel" && busy) {
                    var cancelWhenProving=new System.Windows.Threading.DispatcherTimer();
                    cancelWhenProving.Interval=TimeSpan.FromMilliseconds(100);
                    cancelWhenProving.Tick+=(s,e)=>{
                        if(Has("batch") || clock.Elapsed.TotalSeconds>12){
                            cancelWhenProving.Stop();flow.Stop.Cancel();
                        }
                    };
                    cancelWhenProving.Start();
                }
            }
        }));
        return app.Run();
    }
    void Capture() {
        var root=(FrameworkElement)win.Content;
        var size=new Size(790,920);
        root.Measure(size);
        root.Arrange(new Rect(size));
        root.UpdateLayout();
        Tick();root.UpdateLayout();
        var image=new RenderTargetBitmap(790,920,96,96,PixelFormats.Pbgra32);
        var visual=new DrawingVisual();
        using (var dc=visual.RenderOpen()) {
            dc.DrawRectangle(win.Background,null,new Rect(size));
            var brush=new VisualBrush(root) {
                ViewboxUnits=BrushMappingMode.Absolute, Viewbox=new Rect(size)
            };
            dc.DrawRectangle(brush,null,new Rect(size));
        }
        image.Render(visual);
        var png=new PngBitmapEncoder();
        png.Frames.Add(BitmapFrame.Create(image));
        using(var f=File.Create(capture+".png")) png.Save(f);
        File.WriteAllText(capture+".txt",T("Status").Text+"\n"+T("Hint").Text+"\n"+F<System.Windows.Controls.TextBox>("Report").Text);
        Application.Current.Shutdown();
    }
}
#endif
