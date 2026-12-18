// SPDX-License-Identifier: Apache-2.0
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Threading;
using Microsoft.Win32;
using Row=System.Collections.Generic.Dictionary<string,object>;
[assembly:AssemblyTitle("GSZKR Point Maker")]
[assembly:AssemblyVersion("0.4.7.0")]

internal sealed partial class Maker {
    readonly Window win;
    readonly Dictionary<string,Row> events=new Dictionary<string,Row>();
    readonly Stopwatch clock=new Stopwatch();
    readonly DispatcherTimer timer=new DispatcherTimer();
    string output=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"GSZKR","Points");
    bool ru=CultureInfo.CurrentUICulture.TwoLetterISOLanguageName=="ru";
    bool busy,closing,cpu,genesis,publicNode;
    int scope;
    bool absolute,querying,failed;
    long network;
    TextBox Goal{get{return F<TextBox>("Goal");}}
    long Target{get{long n;return absolute && scope==2 && long.TryParse(Goal.Text,NumberStyles.None,CultureInfo.InvariantCulture,out n)?n:0;}}
    async void Lookup(){
        if(busy || querying || scope!=2)return;
        long previous=network-5100;
        querying=true;failed=false;network=0;
        absolute=true;Reset();
        Goal.Focus();Goal.SelectAll();
        var query=new Flow{Tip=true,Online=false};
        long value=0;
        query.Update=(name,row)=>{if(name=="tip")long.TryParse(Flow.V(row,"height"),out value);};
        int rc=await Task.Run(()=>query.Run());
        query.Stop.Dispose();querying=false;
        failed=rc!=0 || value<=5100;
        network=failed?0:value;
        if(!failed && absolute && !busy && (Goal.Text=="" || Target==previous))Goal.Text=(network-5100).ToString();
        Render();
    }
    int[] Targets{get{return scope==1?new[]{1,2,62,64,128,256}:Flow.Heights;}}
    void Scope(int index){
        if(busy || scope==index)return;
        scope=index;input=null;absolute=false;
        count=genesis?Targets[0]:1;
        Choices();Reset();
    }
    int count=1,code=-1;
    string input,phase="";
    Flow flow;
    const string lime="#D6F66E",amber="#FFCF7D",red="#FF968A",white="#F3F6F7",quiet="#A9B6BF";
    T F<T>(string name) where T:class {return (T)win.FindName(name);}
    Button B(string name){return F<Button>(name);}
    TextBlock T(string name){return F<TextBlock>(name);}
    CheckBox Online {get{return F<CheckBox>("Online");}}
    string L(string a,string b){return ru?a:b;}
    Brush Ink(string hex){return (Brush)new BrushConverter().ConvertFromString(hex);}
    bool Has(string key){return events.ContainsKey(key);}
    string V(string key,string field){return Has(key)?Flow.V(events[key],field):"";}
    long H(string key,string field="height"){long n;return Int64.TryParse(V(key,field),out n)?n:0;}
    string Num(long n){return n==0?"—":n.ToString("N0",CultureInfo.InvariantCulture).Replace(",","\u202F");}
    string Sec(long n){return (n/1000.0).ToString("0.0",ru?CultureInfo.GetCultureInfo("ru-RU"):CultureInfo.InvariantCulture)+L(" с"," s");}
    bool Saved {get{return flow!=null && flow.Saved!=null;}}
    Maker(){
        using(var stream=Flow.Asset("layout"))win=(Window)XamlReader.Load(stream);
        win.MaxHeight=Math.Max(win.MinHeight,SystemParameters.WorkArea.Height);
        win.Height=Math.Min(win.Height,win.MaxHeight);
        LoadLogin();
        StartupBox.Click+=(s,e)=>LoginClicked();
        Choices();
        B("Headers").Click+=(s,e)=>Scope(0);
        B("Kernels").Click+=(s,e)=>Scope(1);
        B("HeightMode").Click+=(s,e)=>Lookup();
        Goal.TextChanged+=(s,e)=>{if(!busy && scope==2){absolute=Goal.Text!="";Reset();}};
        Goal.GotKeyboardFocus+=(s,e)=>{if(!busy && scope==2 && Goal.Text!=""){absolute=true;Reset();}};
        B("Network").Click+=(s,e)=>{publicNode=!publicNode;Render();};
        B("Share").Click+=(s,e)=>{if(!publicNode||AllowInternet(false))RunNode();};
        B("Both").Click+=(s,e)=>Scope(2);
        B("Extend").Click+=(s,e)=>SetMode(false);
        B("Genesis").Click+=(s,e)=>SetMode(true);
        timer.Interval=TimeSpan.FromMilliseconds(500);
        timer.Tick+=(s,e)=>Tick();
        win.SizeChanged+=(s,e)=>Tick();
        B("Lang").Click+=(s,e)=>{ru=!ru;Render();};
        B("Device").Click+=(s,e)=>{cpu=!cpu;Reset();};
        B("Browse").Click+=(s,e)=>{
            var d=new OpenFileDialog{Filter=scope==1?"Grin kernels|*.gskpoint":"Grin (*.gsz, *.gspoint)|*.gsz;*.gspoint",CheckFileExists=true};
            if(d.ShowDialog(win)==true)Select(d.FileName);
        };
        B("Reset").Click+=(s,e)=>{input=null;Reset();};
        B("Continue").Click+=(s,e)=>{if(Saved)Select(flow.Saved);};
        B("Audit").Click+=(s,e)=>{if(!busy)Begin(true);};
        B("Start").Click+=(s,e)=>{
            if(busy){flow.Stop.Cancel();Render();}else Begin();
        };
        B("Folder").Click+=(s,e)=>{
            try {
                Directory.CreateDirectory(output);
                Process.Start(new ProcessStartInfo(output){UseShellExecute=true});
            } catch(Exception) {Notice(L("Не удалось открыть папку.","Cannot open the output folder.")+" "+output);}
        };
        win.PreviewDragOver+=(s,e)=>{
            e.Effects=!busy && e.Data.GetDataPresent(DataFormats.FileDrop)?DragDropEffects.Copy:DragDropEffects.None;
            e.Handled=true;
        };
        win.PreviewDrop+=(s,e)=>{
            e.Handled=true;
            if(busy)return;
            string[] files=e.Data.GetData(DataFormats.FileDrop) as string[];
            if(files!=null && files.Length==1)Select(files[0]);
            else Notice(L("Перетащите одну точку.","Drop one point."));
        };
        win.Closing+=(s,e)=>{if(busy){e.Cancel=true;closing=true;flow.Stop.Cancel();Render();}};
        Online.Click+=(s,e)=>Reset();
        Render();
    }
    void Notice(string text){MessageBox.Show(win,text,"GSZKR",MessageBoxButton.OK,MessageBoxImage.Information);}
    void Choices(){
        F<System.Windows.Controls.Primitives.UniformGrid>("Counts").Children.Clear();
        foreach(int n in genesis?Targets:new[]{1,4,8,16,32,64}){
            var b=new Button{Content=(genesis?"":"+")+n,Tag=n,Padding=new Thickness(3,9,3,9),Margin=new Thickness(0,0,6,0)};
            b.Click+=(s,e)=>{absolute=false;count=(int)((Button)s).Tag;Reset();};
            F<System.Windows.Controls.Primitives.UniformGrid>("Counts").Children.Add(b);
        }
    }
    void SetMode(bool scratch){
        if(busy || genesis==scratch)return;
        genesis=scratch;absolute=false;
        input=null;
        count=genesis?Targets[0]:1;
        Choices();
        Reset();
    }
    void Select(string file){
        string ext=Path.GetExtension(file).ToLowerInvariant();
        if(scope==1 && ext!=".gskpoint"){Notice(L("Выберите .gskpoint","Select a .gskpoint file"));return;}
        if(scope!=1 && ext!=".gsz" && ext!=".gspoint"){Notice(L("Нужен файл .gsz или .gspoint.","Select a .gsz or .gspoint file."));return;}
        if(genesis)SetMode(false);
        input=file;absolute=false;Reset();
    }
    void Reset(){
        if(busy)return;
        events.Clear();flow=null;code=-1;phase="";clock.Reset();
        F<Expander>("Details").IsExpanded=false;
        Render();
    }
    async void Begin(bool audit=false){
        if(busy)return;
        if(!audit && absolute){
            if(Target<62 || (!genesis && input==null && Target<=62)){
                Notice(L("Укажите высоту от 62 и выше исходной точки.","Enter a height of at least 62, above the starting point."));return;
            }
            if(Target>256 && MessageBox.Show(win,L("Считать до высоты ","Prove through height ")+Num(Target)+L("? Длинная история может занять месяцы. Каждые 64 блока сохраняется пара для продолжения.","? A long history may take months. A resumable pair is saved every 64 blocks."),"GSZKR",MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)!=MessageBoxResult.Yes)return;
        }
        Reset();
        busy=true;
        flow=new Flow{Target=audit?0:Target,Audit=audit,Scope=new[]{"headers","kernels","headers+kernels"}[scope],Genesis=genesis,Count=count,Input=input,Output=output,Device=cpu?"cpu":"auto",Online=!audit && scope!=1 && Online.IsChecked==true};
        flow.Update=(name,row)=>win.Dispatcher.Invoke(new Action(()=>{
            if(name=="retry" && Flow.V(row,"operation")=="tip"){network=0;failed=true;}
            if(name=="tip"){network=long.Parse(Flow.V(row,"height"));failed=false;}
            if(name=="checkpoint"){foreach(var key in new[]{"result","kernel_input","kernel_join","kernel_result","headers","archive","join","verify","batch"})events.Remove(key);}
            events[name]=row;
            if(!name.StartsWith("node_") && name!="finish" && name!="failure")phase=name;
            Render();
        }));
        clock.Restart();timer.Start();Render();
        try{code=await Task.Run(()=>flow.Run());}catch(Exception){code=1;}
        busy=false;clock.Stop();timer.Stop();flow.Stop.Dispose();
        Render();
        if(closing)win.Close();
#if QA
        if(capture!=null)Capture();
#endif
    }
    void Tick(){
        T("Timer").Text=clock.Elapsed.TotalSeconds>0 ? clock.Elapsed.ToString(@"hh\:mm\:ss"):"";
        double weight=Has("node_successor")||code==0?1:Has("node_started")?.89:Saved?.84:Has("kernel_join")?.81:Has("kernel_input")?.75:Has("verify")?.7:Has("join")?.57:H("batch","part")==2?.47:Has("batch")?.34:Has("base")?.2:busy?.08:0;
        if(busy && Has("plan") && Target>H("plan") && !Saved){
            double last=Has("checkpoint")?H("checkpoint"):H("plan");
            weight=(last-H("plan")+weight*Math.Min(64,Target-last))/(Target-H("plan"));
        }
        F<Border>("Bar").Width=Math.Floor(F<Grid>("Rail").ActualWidth*weight);
    }
    void State(string title,string hint,string color=white){
        T("Status").Text=title;T("Status").Foreground=Ink(color);
        if(!busy && code!=0 && Has("checkpoint"))hint+=L(" Продолжить с "," Resume from ")+V("checkpoint","file")+" (H "+H("checkpoint")+").";
        if(Has("cleanup_warning"))hint+=L(" Временные файлы не удалились."," Temporary files remain.");
        if(Has("report_warning"))hint+=L(" Не удалось записать отчёт."," Failed to save the report.");
        T("Hint").Text=hint;
    }
    string Problem(){
        switch(flow.Phase){
            case "runtime":case "environment":return L("Проверьте папки runtime и data рядом с программой. При ошибке CUDA выберите «Только CPU».","Check the runtime and data folders next to this app. If CUDA failed, try CPU only.");
            case "target":return L("Цель должна быть выше исходной точки и доступна в Mainnet. Проверьте связь с пирами.","Choose a target above the starting point and within Mainnet. Check connectivity.");
            case "archive":return L("Не удалось получить и проверить ядра у архивных пиров. Повторите позже.","Could not verify kernels from archive peers. Retry later.");
            case "kernels":return L("Проверьте точку ядер и её соответствие заголовку.","Check the kernel point and matching header.");
            case "checking":case "input":return L("Проверьте исходный файл. Нужна полная точка Mainnet высотой от 62.","Select a valid Mainnet history point at height 62 or above.");
            case "fetch":return L("Не удалось получить связный фрагмент. Проверьте интернет и исходящий TCP 3414. Повторите позже.","No linked headers received. Check internet access and outbound TCP 3414. Retry later.");
            case "batch":case "leaf_done":case "join":return L("Вычисление прервано. Проверьте память. Можно выбрать CPU и повторить.","Proving stopped. Check free memory or retry on CPU.");
            case "output":return L("Не удалось сохранить файл. Проверьте права и свободное место.","Cannot save output. Check permissions and free space.");
            case "node":return L("Доказательство сохранено. Откройте файл в Point Check для повторной проверки ноды.","Proof saved. Retry the node check in Point Check.");
            default:return L("Откройте подробности. Проверьте свободное место и выбранную точку.","See details. Check available space and input file.");
        }
    }
    void Verdict(){
        if(flow!=null && flow.Audit){
            if(busy)State(L("Проверяем файл локально…","Verifying locally…"),L("Без обращения к пирам","No peer connections"));
            else if(code==0 && scope==0)State(L("Точка заголовков проверена","Header point verified"),
                L("Нода стартовала без пиров на высоте ","Node started with zero peers at height ")+Num(H("node_started"))+".",lime);
            else if(code==0 && scope==1 && H("kernel_verified")==0)State(L("Доказательство ядер проверено","Kernel proof verified"),L("Для сверки с заголовком нужна парная точка.","Use a pair to check the header binding."),lime);
            else if(code==0)State(scope==1?L("Точка ядер проверена","Kernel point verified"):L("Обе точки проверены","Both points verified"),
                L("Высота ","Height ")+Num(H("kernel_verified"))+L("   ·   Ядер ","   ·   Kernels ")+Num(H("kernel_verified","count"))+L("   ·   Корень и размер MMR совпали","   ·   MMR size and root match"),lime);
            else State(code==3?L("Остановлено","Stopped"):L("Проверка не пройдена","Verification failed"),scope==0?L("Проверьте файл заголовков .gspoint или .gsz.","Check the .gspoint or .gsz header file."):L("Проверьте файл и парную точку с тем же именем для режима 1 + 2.","Check your file and the matching file for mode 1 + 2."),amber);
            return;
        }
        string ending=Saved?Path.GetFileName(flow.Saved):"";
        if(!busy){
            if(code==0 && scope==1)State(L("Точка ядер проверена","Kernel point verified"),L("Корень и размер MMR совпали с заголовком ","MMR root and size match header ")+Num(H("result"))+".",lime);
            else if(code==0 && scope==2)State(L("Обе точки проверены на высоте ","Both points verified at height ")+Num(H("result")),
                L("Старт ноды по заголовкам подтверждён.","Header-based node start confirmed.")+(Has("node_successor")?L(" Принят заголовок "," Accepted header ")+Num(H("node_successor")):""),lime);
            else if(code==0 && Has("node_successor"))State(L("Точка создана и проверена в Mainnet","Point created and checked on Mainnet"),
                L("Нода стартовала на ","The node started at ")+Num(H("node_started"))+L(" и приняла заголовок "," and accepted header ")+Num(H("node_successor"))+".",lime);
            else if(code==0)State(L("Точка создана. Старт ноды подтверждён","Point created. Node start confirmed"),
                L("Проверка без сети. ","Offline check. ")+ending,lime);
            else if(code==2)State(L("Точка готова. Старт совпал","Point saved. Start matched"),
                L("Продолжение за 90 с не подтверждено. Откройте файл в Point Check позднее.","No next header in 90 s. Retry later in Point Check."),amber);
            else if(code==3)State(L("Остановлено","Stopped"),Saved?L("Точка сохранена. ","Point saved. ")+ending:L("Новая точка не записана.","No new file was saved."),amber);
            else if(code==1)State(Saved?L("Точка создана. Проверка прервана","Point created. Check incomplete"):L("Точка не создана","No point created"),Problem(),red);
            else if(scope!=0)State(L("Готово к расчёту в Mainnet","Ready to prove on Mainnet"),
                scope==1?L("Проверим подписи и сумму эксцессов. Точка ядер сама по себе не запускает ноду.","Verify signatures and the sum of excesses. A kernel point alone cannot start the node."):L("Нужны .gspoint и .gskpoint с одним именем. Для теста используйте встроенную пару.","Use matching .gspoint and .gskpoint files with the same name or use the built-in pair."));
            else if(genesis)State(L("Готово к расчёту с нуля","Ready to prove from genesis"),
                L("Для запуска ноды нужна высота от 62. Программа скачает заголовки и рассчитает обе части на этом компьютере.",
                  "The node needs height 62 or above. The app downloads the headers and proves both parts locally."));
            else State(L("Готово к запуску","Ready to start"),
                L("Нажмите «Создать точку». Программа сама скачает заголовки у пиров и проверит их связь с точкой.",
                  "Click Create point. The app downloads headers from peers and checks their link to the starting point."));
            return;
        }
        if(flow.Stop.IsCancellationRequested){State(L("Остановка…","Stopping…"),L("Завершаем локальные процессы.","Closing local workers."),amber);return;}
        string device=V("device","device")=="cuda"?"NVIDIA CUDA":"CPU";
        if(phase=="retry")State(L("Ждём повторного подключения к пирам…","Waiting to reconnect to peers…"),L("Повторная попытка через 22 секунды.","Retrying after 22 seconds."),amber);
        else if(phase=="archive")State(L("Проверяем архивный блок ","Checking archive block ")+Num(H("archive")),V("archive","peer"),lime);
        else if(phase.StartsWith("kernel") && !Saved){
            State(phase=="kernel_join"?L("Объединяем доказательства ядер…","Joining kernel proofs…"):L("Проверяем ядра…","Verifying kernels…"),device+"   ·   "+L("Индексы ядер ","Kernel indices ")+V("kernel_input","first")+"–"+V("kernel_input","last"),lime);
        }else if(phase=="node" || Saved){
            if(Has("node_successor"))State(L("Заголовок принят. Закрываем ноду…","Header accepted. Closing the node…"),ending,lime);
            else if(Has("node_started") && flow.Online)State(L("Старт совпал. Ждём следующий заголовок","Start matched. Waiting for the next header"),
                L("Пиров  ","Peers  ")+V("node_waiting","peers")+"     "+V("node_waiting","seconds")+L(" из 90 с"," / 90 s"),lime);
            else State(L("Проверяем старт ноды…","Checking the node start…"),ending,lime);
        } else if(genesis && !Has("checkpoint") && (phase=="batch" || phase=="leaf_done")){
            State(L("Доказательство ","Proof ")+V("batch","part")+L(" из 2"," of 2")+L("   ·   заголовки ","   ·   headers ")+V("batch","first")+"–"+V("batch","last"),
                device+"   ·   "+L("Расчёт с нуля может занять несколько часов.","Proving from genesis can take hours."),lime);
        } else if(phase=="batch" || phase=="leaf_done" || phase=="join" || phase=="verify"){
            State((phase=="batch" || phase=="leaf_done")?L("Строим доказательство фрагмента…","Proving the new headers…"):phase=="join"?L("Объединяем два доказательства…","Joining the two proofs…"):L("Проверяем новую точку…","Verifying the new point…"),
                device+"   ·   "+(device=="CPU"?L("На процессоре расчёт может занять десятки минут.","CPU proving may take tens of minutes."):L("Выполняется на вашей видеокарте.","Running on your graphics card.")),lime);
        } else if(phase=="fetch")State(L("Скачиваем заголовки из Grin Mainnet…","Downloading Grin Mainnet headers…"),L("Ждём связный фрагмент от пиров. Файл точки остаётся на компьютере.","Waiting for linked headers from peers. The point stays on this computer."),lime);
        else if(genesis)State(L("Проверяем начальное состояние Grin…","Checking the genesis state…"),L("Запускаем генератор GSZKR для Windows.","Starting the GSZKR prover for Windows."),lime);
        else State(L("Подготовка и проверка исходной точки…","Preparing and verifying the starting point…"),L("Запускаем генератор GSZKR для Windows.","Starting the GSZKR prover for Windows."),lime);
    }
    void Highlight(Button b,bool active){
        b.Background=Ink(active?lime:"#283138");
        b.Foreground=Ink(active?"#141A0D":white);
    }
    string ByteCount(long n){
        bool few=n%10>=2 && n%10<=4 && (n%100<12 || n%100>14);
        return (n==0?"0":Num(n))+L(few?" байта":" байт",n==1?" byte":" bytes");
    }
    string Bytes(Row t,string k){
        long n;
        return Int64.TryParse(Flow.V(t,k),out n)?ByteCount(n):"—";
    }
    void Network(StringBuilder details){
        object value;
        Row t=null;
        if(Has("headers") && events["headers"].TryGetValue("traffic",out value))t=value as Row;
        var box=F<Border>("Traffic");
        box.Visibility=t==null?Visibility.Collapsed:Visibility.Visible;
        if(t==null)return;
        long first=H("headers","first"),last=H("headers","last");
        string range=first==last?L("Блок ","Block ")+Num(first):L("Блоки ","Blocks ")+Num(first)+"–"+Num(last);
        string peer=L("Пир  ","Peer  ")+V("headers","peer")+"    ·    "+range+"    ·    "+
            (first==last?L("Вес заголовка — ","Header size — "):L("Вес заголовков — ","Combined header size — "))+Bytes(t,"header_bytes");
        string prefix=Flow.V(t,"complete")=="True"?"":"≥ ";
        string traffic=L("От пира  ","From peer  ")+Bytes(t,"received_bytes")+L("    ·    Отправлено пиру  ","    ·    To peer  ")+Bytes(t,"sent_bytes")+
            L("    ·    Все пиры ↓↑  ","    ·    All peers ↓↑  ")+prefix+Bytes(t,"all_bytes");
        T("Peer").Text=peer;
        T("Bytes").Text=traffic;
        box.ToolTip=L("Трафик Grin P2P при загрузке заголовков с учётом параллельных запросов. Без DNS, TCP/IP и последующей проверки нодой.",
            "Grin P2P traffic for the header download, including parallel requests. Excludes DNS, TCP/IP and the later node check.");
        details.AppendLine(peer);
        details.AppendLine(traffic);
        details.AppendLine(L("Все соединения загрузки","All download connections")+"    ↓ "+prefix+Bytes(t,"all_received_bytes")+"    ↑ "+prefix+Bytes(t,"all_sent_bytes"));
        details.AppendLine((string)box.ToolTip);
    }
    void Render(){
        RenderLogin();
        B("Network").Content=publicNode?L("Интернет","Internet"):"LAN";
        B("Network").Foreground=Ink(publicNode?amber:white);
        B("Network").ToolTip=L("Нажмите, чтобы выбрать LAN или все IPv4-интерфейсы. В режиме «Интернет» файлы доступны любому, кто подключится к TCP 19451.",
            "Toggle LAN or all IPv4 interfaces. In Internet mode anyone reaching TCP 19451 can fetch proofs.");
        B("Share").Content=L("Обновлять и раздавать","Update and share");
        B("Share").IsEnabled=!busy && !querying;
        B("Share").ToolTip=L("Все точки Mainnet · TCP 19451 · Расчёт может занять дни","All Mainnet proofs · TCP 19451 · Proving may take days");
        B("Lang").Content=ru?"EN":"RU";
        T("TitleText").Text=L("Создать точку истории","Create a history point");
        B("Headers").Content=L("1   Заголовки","1   Headers");
        B("Kernels").Content=L("2   Ядра","2   Kernels");
        B("Both").Content=L("1 + 2   Заголовки и ядра","1 + 2   Headers and kernels");
        Highlight(B("Headers"),scope==0);Highlight(B("Kernels"),scope==1);Highlight(B("Both"),scope==2);
        Online.Visibility=scope==1?Visibility.Collapsed:Visibility.Visible;
        B("Extend").Content=L("Продлить точку","Extend a point");
        B("Genesis").Content=L("С нуля","From genesis");
        Highlight(B("Extend"),!genesis);
        Highlight(B("Genesis"),genesis);
        B("Browse").Visibility=genesis?Visibility.Collapsed:Visibility.Visible;
        T("Intro").Text=genesis?L("Начните с первого блока Grin. Готовая точка не нужна. На CPU расчёт может занять несколько часов.",
                                  "Start with the first Grin block. No existing point is needed. Proving on CPU can take hours."):L("Продлите проверенную точку на несколько блоков. Новое доказательство вычислит ваш компьютер.",
                             "Extend a verified point by a few blocks. Your computer generates the new proof.");
        if(scope!=0){
            T("TitleText").Text=scope==1?L("Создать точку ядер","Create a kernel point"):L("Заголовки и ядра","Headers and kernels");
            T("Intro").Text=L("После блока 256 ядра загружаются у архивных пиров. Для теста на CPU выберите +1.","After block 256 the app fetches kernels from archive peers. Choose +1 for a CPU test.");
        }
        F<Border>("Inputs").IsEnabled=!busy;
        B("Browse").Content=L("Своя точка","Choose point");
        B("Reset").Content=L("Встроенная","Use sample");
        B("Reset").Visibility=input==null?Visibility.Collapsed:Visibility.Visible;
        T("BaseTitle").Text=genesis?L("Начало истории","Starting block"):input==null?L("Исходная точка из GSZKR","Built-in GSZKR point"):L("Ваша исходная точка","Your starting point");
        T("Base").Text=genesis?"Grin Mainnet    /    Genesis    /    0":input==null?scope!=0?"Grin Mainnet    /    62":"Grin Mainnet    /    4\u202F134\u202F220":Path.GetFileName(input);
        T("SizeTitle").Text=genesis?L("До какой высоты считать","Target height"):L("Сколько блоков добавить","Blocks to add");
        T("DeviceTitle").Text=L("Вычисления","Prover");
        B("Device").Content=cpu?L("Только CPU","CPU only"):L("Авто · GPU / CPU","Auto · GPU / CPU");
        B("Device").ToolTip=L("Нажмите для смены. Авто выбирает NVIDIA sm_89 или процессор.","Click to switch. Auto selects NVIDIA sm_89 or the CPU.");
        foreach(Button b in F<System.Windows.Controls.Primitives.UniformGrid>("Counts").Children){
            Highlight(b,!absolute && (int)b.Tag==count);
        }
        F<StackPanel>("HeightPanel").Visibility=scope==2?Visibility.Visible:Visibility.Collapsed;
        Highlight(B("HeightMode"),absolute);
        B("HeightMode").Content=L("Высота","Height");
        B("HeightMode").IsEnabled=!querying;
        Goal.Opacity=absolute?1:.65;
        T("Tip").Text=querying?L("Запрашиваем высоту у пиров…","Querying Mainnet peers…"):network>0?
            "Mainnet   "+Num(network)+"  −  5 100  =  "+Num(network-5100):
            failed?L("Нет согласия пиров. Нажмите «Высота» ещё раз.","No peer agreement. Click Height to retry."):L("Нажмите «Высота» для запроса Mainnet","Click Height to query Mainnet");
        T("Reason").Text=L("Снимок PIBD отстаёт от вершины. Отступ 5 100 блоков (≈ 85 ч) оставляет точку до снимка с запасом на реорганизации. Цель можно изменить.","A 5,100-block margin (≈85 h) places the point before the recent PIBD snapshot and allows for reorgs. You can edit the target.");
        Online.Content=L("После расчёта также проверить следующий заголовок в Mainnet","Also check the next header on Mainnet after proving");
        T("Lab0").Text=L("Исходная высота","Starting height");
        T("Lab1").Text=L("Новая точка","New point");
        T("Lab2").Text=L("Старт ноды","Node start");
        long start=Has("plan")?H("plan"):Has("base")?H("base"):genesis?0:input==null?(scope==0?4134220:62):0;
        string range=start==0 && !genesis?L("после проверки точки","after point verification"):
            Num(start+1)+(count==1?"":" – "+Num(start+count));
        if(absolute)range=Has("headers")?Num(H("headers","first"))+" – "+Num(H("headers","last")):L("до ","to ")+Num(Target);
        T("Download").Text=Has("headers")?L("Скачано из Mainnet   ·   ","Downloaded from Mainnet   ·   ")+range+"   ·   "+Sec(H("headers","fetch_ms")):
            L("Загрузка из Grin Mainnet   ·   ","Download from Grin Mainnet   ·   ")+range;
        T("Num0").Text=genesis?"0":Num(start);
        T("Num1").Text=Num(absolute?Target:Has("result")?H("result"):genesis || start>0?start+count:0);
        T("Num2").Text=Num(H("node_started"));
        bool valid=Has("node_started") && H("node_started")==H("result") && V("node_started","hash")==V("result","hash");
        T("Step0").Text=genesis?(Has("base")?"✓  Genesis":"Genesis"):Has("base")?L("✓  Проверена","✓  Verified"):L("Точка истории","History point");
        T("Step1").Text=Saved?L("✓  Записана","✓  Saved"):absolute?(Has("checkpoint")?L("Сохранено до ","Saved to ")+Num(H("checkpoint")):L("Выбранная высота","Selected height")):L("Цель   ","Target   ")+(genesis?"":"+")+count;
        T("Step2").Text=valid?L("✓  Хеш совпал","✓  Hash matched"):L("До связи с пирами","Before peering");
        if(scope==1){
            T("Lab2").Text=L("Ядер проверено","Kernels verified");
            T("Num2").Text=Num(H("kernel_result","count"));
            valid=Has("kernel_result");
            T("Step2").Text=valid?L("✓  MMR совпал","✓  MMR matched"):L("До точки включительно","Through checkpoint");
        }
        if(scope!=0 && !genesis && !Has("base"))T("Step0").Text=scope==1?L("Точка ядер","Kernel point"):L("Пара точек","Point pair");
        for(int i=0;i<3;++i){
            bool ok=i==0?Has("base"):i==1?Saved:valid;
            T("Step"+i).Foreground=Ink(ok?lime:quiet);
            T("Num"+i).Foreground=Ink(ok?white:i==0?white:quiet);
        }
        B("Start").Content=busy?L("Остановить","Stop"):L("Создать точку","Create point");
        B("Start").Background=Ink(busy?amber:lime);
        B("Start").IsEnabled=busy?!flow.Stop.IsCancellationRequested:!querying;
        B("Audit").Content=L("Проверить","Verify");
        B("Audit").Visibility=!querying && !genesis && !busy && !Saved?Visibility.Visible:Visibility.Collapsed;
        B("Audit").ToolTip=L("Проверить исходную точку без сети и расчёта","Verify the input offline without proving");
        if(flow!=null && flow.Audit){
            T("Lab1").Text=scope==0?L("Высота в доказательстве","Proven height"):L("Ядер проверено","Kernels verified");
            T("Num0").Text=Num(H(scope==0?"node_proof":"kernel_verified"));
            T("Num1").Text=Num(scope==0?H("node_proof"):H("kernel_verified","count"));
            T("Lab2").Text=scope==1?"MMR":L("Старт ноды","Node start");
            T("Num2").Text=scope==1?(code==0?"✓":"—"):Num(H("node_started"));
            T("Step0").Text=T("Step1").Text="";
            T("Step2").Text=code==0 && scope!=1?L("Пиров  0","Peers  0"):"";
            for(int i=0;i<3;++i)T("Num"+i).Foreground=Ink(code==0?white:quiet);
            T("Download").Text=L("Локальная проверка без сети","Offline verification");
        }
        B("Folder").Content=L("Открыть папку","Open folder");
        B("Continue").Content=L("Продлить результат","Extend result");
        B("Continue").Visibility=Saved&&!busy?Visibility.Visible:Visibility.Collapsed;
        F<Expander>("Details").Header=L("Подробности","Details");
        T("Foot").Text=Saved?L("Сохранено   ·   ","Saved   ·   ")+Path.GetFileName(flow.Saved):L("Windows x64   ·   Авто выбирает NVIDIA RTX 40 или процессор.",
            "Windows x64   ·   Auto uses an NVIDIA RTX 40 GPU or the CPU.");
        if(scope==2 && !busy)B("Start").Content=L("Создать обе точки","Create both points");
        if(Has("kernel_saved"))T("Foot").Text+="  +  "+V("kernel_saved","file");
        Verdict();Tick();
        var details=new StringBuilder();
        details.AppendLine(L("Папка результатов","Output folder")+"    "+output);
        if(Has("device"))details.AppendLine("RISC Zero 3.1.0    "+V("device","device")+"    "+V("device","source"));
        if(Has("device"))details.AppendLine("Worker SHA-256    "+V("device","worker_sha256"));
        if(Has("base"))details.AppendLine("H = "+H("base")+"    "+V("base","hash"));
        Network(details);
        if(Has("node_proof") && flow!=null && flow.Audit){
            details.AppendLine("Header MMR    "+V("node_proof","root"));
            details.AppendLine("History SHA-256    "+V("node_input","sha256"));
        }
        if(Has("kernel_verified")){
            details.AppendLine("Verified header    "+V("kernel_verified","hash"));
            details.AppendLine("Verified MMR    "+V("kernel_verified","root"));
            details.AppendLine("SHA-256    "+V("kernel_verified","sha256"));
        }
        if(Has("checkpoint"))details.AppendLine(V("checkpoint","folder")+" / "+V("checkpoint","file")+"    H = "+H("checkpoint"));
        if(Has("archive"))details.AppendLine("Archive    "+V("archive","peer")+"    H = "+H("archive")+"    ↓ "+ByteCount(H("archive","received_bytes"))+"    ↑ "+ByteCount(H("archive","sent_bytes")));
        if(Has("kernel_input"))details.AppendLine(V("kernel_input","source")+"    "+V("kernel_input","count")+"    "+ByteCount(H("kernel_input","bytes")));
        if(Has("kernel_result")){
            details.AppendLine("Kernels    "+V("kernel_result","count")+"    "+Sec(H("kernel_result","proof_ms")));
            details.AppendLine("Kernel MMR    "+V("kernel_result","root"));
            details.AppendLine("Excess sum    "+V("kernel_result","sum"));
            details.AppendLine("Kernel SHA-256    "+V("kernel_result","sha256"));
        }
        if(Has("headers")){
            details.AppendLine(L("Буфер доказательства    ","Proof input buffer    ")+H("headers","first")+" – "+H("headers","last")+"    "+ByteCount(H("headers","bytes"))+"    "+Sec(H("headers","fetch_ms")));
            details.AppendLine("Headers SHA-256    "+V("headers","sha256"));
        }
        if(Has("result")){
            details.AppendLine("H = "+H("result")+"    "+V("result","hash"));
            details.AppendLine("SHA-256    "+V("result","sha256"));
            details.AppendLine("Proof + join    "+Sec(H("result","proof_ms")));
        }
        if(Has("node_started"))details.AppendLine("Node H = "+H("node_started")+"    "+V("node_started","hash"));
        if(Has("node_successor"))details.AppendLine("H+1 = "+H("node_successor")+"    "+V("node_successor","hash"));
        if(!busy && flow!=null && flow.Detail!="")details.AppendLine(flow.Detail);
        F<TextBox>("Report").Text=details.ToString();
    }
    void StartAtLogin(object sender,EventArgs e){
        win.ContentRendered-=StartAtLogin;
        win.Dispatcher.BeginInvoke(new Action(RunNode));
    }
    [STAThread]
    public static int Main(string[] args){
        if(args.Length>0 && args[0]=="--json")return Flow.Command(args);
#if QA
        if(args.Length==1 && args[0]=="--test-login")return LoginTest();
#endif
        var app=new Application();
        var view=new Maker();
#if QA
        if(args.Length>0 && args[0]=="--render")return view.Test(app,args);
#endif
        if(args.Length>0 && args[0]=="--login-node"){
            if(args.Length!=3 || view.login!=String.Join(" ",args))return 2;
            view.publicNode=args[1]=="internet";view.cpu=args[2]=="cpu";view.Render();
            view.win.ContentRendered+=view.StartAtLogin;
        }
        else if(args.Length==1)view.Select(args[0]);
        return app.Run(view.win);
    }
}
