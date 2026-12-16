// SPDX-License-Identifier: Apache-2.0
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using Row = System.Collections.Generic.Dictionary<string,object>;

// One local proof per run. No shell parameters carry filenames or commands.
internal sealed class Flow {
    internal int Count=4;
    internal long Target;
    internal bool Tip;
    internal string Device="auto", Input, Output, Saved, Phase="prepare", Detail="";
    internal bool Online=true;
    internal bool Genesis, Audit;
    internal string Scope="headers";
    bool Only {get{return Scope=="kernels";}}
    bool Pair {get{return Scope=="headers+kernels";}}
    internal static readonly int[] Heights={62,64,80,96,128,256};
    string Mode { get { return Genesis?"genesis":Input==null?"bundled":"custom"; } }
    bool Valid() {
        return (Scope=="headers" || Only || Pair) && (!Only || !Online) && (Device=="auto" || Device=="cuda" || Device=="cpu") &&
            (Target!=0 ? Pair && !Audit && Target>=62 && (!Genesis || Input==null) : Genesis ? Input==null && (Array.IndexOf(Heights,Count)>=0 || Only && (Count==1 || Count==2)) : Count>=1 && Count<=64);
    }
    internal Action<string,Row> Update;
    internal readonly CancellationTokenSource Stop=new CancellationTokenSource();
    readonly JavaScriptSerializer json=new JavaScriptSerializer();
    readonly List<Row> log=new List<Row>();
    readonly Dictionary<string,Row> rows=new Dictionary<string,Row>();
    readonly string job=Path.Combine(Path.GetTempPath(),"GSZKR-Make-"+Guid.NewGuid().ToString("N"));
    string tmp(string name) {return Path.Combine(job,name);}
    public static Stream Asset(string name) {
        var stream=Assembly.GetExecutingAssembly().GetManifestResourceStream(name);
        if(stream==null) throw new InvalidDataException(name);
        return stream;
    }
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
    static extern IntPtr LoadLibraryEx(string path,IntPtr reserved,uint flags);
    [DllImport("kernel32.dll")]
    static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32.dll",CharSet=CharSet.Ansi,ExactSpelling=true)]
    static extern IntPtr GetProcAddress(IntPtr module,string name);
    delegate int Init(uint flags);
    delegate int Cap(out int major,out int minor,int device);
    static bool SupportsGpu() {
        var mod=LoadLibraryEx(Path.Combine(Environment.SystemDirectory,"nvcuda.dll"),IntPtr.Zero,0x800);
        if(mod==IntPtr.Zero)return false;
        try {
            var init=GetProcAddress(mod,"cuInit");
            var check=GetProcAddress(mod,"cuDeviceComputeCapability");
            if(init==IntPtr.Zero || check==IntPtr.Zero)return false;
            int major,minor;
            return ((Init)Marshal.GetDelegateForFunctionPointer(init,typeof(Init)))(0)==0 &&
                ((Cap)Marshal.GetDelegateForFunctionPointer(check,typeof(Cap)))(out major,out minor,0)==0 &&
                major==8 && minor==9;
        }finally{FreeLibrary(mod);}
    }
    readonly List<FileStream> locked=new List<FileStream>();
    string selected;
    string Component(string name) {
        string path=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,name);
        var stream=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read);
        locked.Add(stream);
        using(var sha=SHA256.Create())
            if(BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","")!=Pins.Sha[name])
                throw new InvalidDataException("SHA-256 mismatch: "+name);
        return path;
    }
    internal string NodeWorker(bool cpu) {
        foreach(string path in Pins.Sha.Keys)
            if(path.StartsWith("data/node/") || path.EndsWith(".dll") || path=="runtime/verify.exe" || path=="data/join.elf" || path=="data/batch.elf")Component(path);
        return Component("runtime/"+(!cpu && SupportsGpu()?"cuda":"cpu")+".exe");
    }
    internal void ReleaseNode(){
        foreach(var f in locked)f.Dispose();
        Stop.Dispose();
    }
    static string Hash(string file) {
        using(var stream=File.OpenRead(file))
        using(var sha=SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","").ToLowerInvariant();
    }
    void Send(string key,Row row) {
        rows[key]=row;
        if(key=="checkpoint"){
            var begin=log[0];log.Clear();log.Add(begin);
            if(rows.ContainsKey("plan"))log.Add(rows["plan"]);
        }
        if (key!="node_waiting") log.Add(row);
        if(Update!=null) Update(key,row);
    }
    void Mark(string name) {
        Phase=name;
        Send(name,new Row{{"event",name}});
    }
    internal static string V(Row item,string key) {
        return item!=null && item.ContainsKey(key) ? Convert.ToString(item[key],System.Globalization.CultureInfo.InvariantCulture) : "";
    }
    string Get(string ev,string key) {return rows.ContainsKey(ev) ? V(rows[ev],key) : "";}
    static long H(string value) {long n;return Int64.TryParse(value,out n)?n:-1;}

    int Call(string file,string args,bool node) {
        var ps=new ProcessStartInfo(file,args) { UseShellExecute=false,CreateNoWindow=true,
            RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true,
            WorkingDirectory=job,StandardOutputEncoding=Encoding.UTF8 };
        ps.EnvironmentVariables.Clear();
        foreach(var key in new[]{"SystemRoot","WINDIR","USERPROFILE","LOCALAPPDATA","APPDATA","ProgramData","SystemDrive","NUMBER_OF_PROCESSORS","PROCESSOR_ARCHITECTURE"})
            if(Environment.GetEnvironmentVariable(key)!=null)ps.EnvironmentVariables[key]=Environment.GetEnvironmentVariable(key);
        if(Target>0){
            string folder=Path.GetFullPath(Output);
            if(folder.StartsWith(@"\\"))throw new IOException("select a local folder");
            ps.EnvironmentVariables["GSZKR_OUTPUT"]=folder;
        }
        ps.EnvironmentVariables["TEMP"]=job;
        ps.EnvironmentVariables["TMP"]=job;
        ps.EnvironmentVariables["PATH"]=Environment.SystemDirectory;
        ps.EnvironmentVariables["RAYON_NUM_THREADS"]=Math.Min(12,Environment.ProcessorCount).ToString();
        ps.EnvironmentVariables["RUST_MIN_STACK"]="8388608";
        var q=new ConcurrentQueue<string>();
        using(var proc=new Process{StartInfo=ps}) {
            proc.OutputDataReceived+=(s,e)=>{if(e.Data!=null && e.Data.StartsWith("{"))q.Enqueue(e.Data);};
            proc.ErrorDataReceived+=(s,e)=>{};
            var progress=Stopwatch.StartNew();
            Action flush=()=>{
                string line;
                while(q.TryDequeue(out line)){
                    var item=json.Deserialize<Row>(line);
                    string k=V(item,"event");
                    if(node) {
                        k="node_"+k;
                        item["event"]=k;
                    } else if(k=="failure") {
                        Phase=V(item,"stage");
                        Detail=V(item,"detail");
                    } else if(k!="cancelled") Phase=k;
                    if(k=="checkpoint" || k=="kernel_batch")progress.Restart();
                    if(k=="device")item["worker_sha256"]=Pins.Sha["runtime/"+selected+".exe"].ToLowerInvariant();
                    Send(k,item);
                }
            };
            proc.Start();
            try {
                proc.BeginOutputReadLine();
                proc.BeginErrorReadLine();
                proc.StandardInput.Close();
                var elapsed=Stopwatch.StartNew();
                bool signalled=false;
                double signalledAt=0;
                while(!proc.WaitForExit(130)){
                    flush();
                    if(Stop.IsCancellationRequested && !signalled) {
                        File.WriteAllText(tmp("cancel"),"stop");
                        signalled=true; signalledAt=elapsed.Elapsed.TotalSeconds;
                    }
                    if(signalled && (!node || elapsed.Elapsed.TotalSeconds-signalledAt>2)) break;
                    if(progress.Elapsed.TotalSeconds>(Tip?55:node?140:Genesis?90600:47400) ||
                       (!node && !rows.ContainsKey("environment") && elapsed.Elapsed.TotalSeconds>55)) {
                        throw new TimeoutException("worker timeout");
                    }
                }
                if(proc.HasExited) {proc.WaitForExit();flush();}
                Stop.Token.ThrowIfCancellationRequested();
                return proc.ExitCode;
            } finally {
                if(!proc.HasExited){
                    try {proc.Kill();} catch(InvalidOperationException){}
                    proc.WaitForExit(4000);
                }
            }
        }
    }
    void Proof() {
        if(Tip){
            string worker=Component("runtime/cpu.exe");
            foreach(string dll in new[]{"msvcp140.dll","vcruntime140.dll","vcruntime140_1.dll"})Component("runtime/"+dll);
            if(Call(worker,"--tip",false)!=0 || H(Get("tip","height"))<5100 || H(Get("tip","peers"))<3)
                throw new InvalidDataException("Mainnet tip unavailable");
            return;
        }
        if(!Valid())
            throw new ArgumentException("options");
        Mark("prepare");
        if(Input!=null) {
            Phase="input";
            foreach(string name in Pair?new[]{"input.gsz","input.gskpoint"}:new[]{Only?"input.gskpoint":"input.gsz"}) {
            var file=Path.GetFullPath(name=="input.gskpoint" && Pair?Path.ChangeExtension(Input,".gskpoint"):Input);
            if (file.StartsWith(@"\\") || file.IndexOf(':',2)>=0 ||
                (File.GetAttributes(file)&(FileAttributes.Device|FileAttributes.Directory|FileAttributes.ReparsePoint))!=0)
                throw new InvalidDataException("select a regular local file");
            using(var src=new FileStream(file,FileMode.Open,FileAccess.Read,FileShare.Read))
            using(var dst=new FileStream(tmp(name),FileMode.CreateNew,FileAccess.Write,FileShare.None)) {
                if(src.Length>3*1024*1024 || src.Length<12) throw new InvalidDataException("point size");
                src.CopyTo(dst);
            }
            }
        }
        Phase="prepare";
        Mark("runtime");
        selected=Audit?"cpu":Device=="auto"?(SupportsGpu()?"cuda":"cpu"):Device;
        if(Device=="cuda" && !SupportsGpu())throw new InvalidOperationException("CUDA sm_89 unavailable");
        string exe=Component("runtime/"+selected+".exe");
        foreach(string dll in new[]{"msvcp140.dll","vcruntime140.dll","vcruntime140_1.dll"})Component("runtime/"+dll);
        Component("runtime/verify.exe");
        Component("runtime/check.exe");
        Component("data/batch.elf");
        Component("data/join.elf");
        if(Scope!="headers"){
            foreach(var a in new[]{"early.headers","early.kernels","kernel_batch.elf","kernel_join.elf"})Component("data/"+a);
            if(Mode=="bundled"){
                Component("data/base62.gskpoint");
                if(Pair)Component("data/base62.gspoint");
            }
        }else if(Mode=="bundled")Component("data/GrinSight-Mainnet-4134220.gsz");
        Stop.Token.ThrowIfCancellationRequested();
        if(Audit){
            if(Genesis || Online)throw new InvalidDataException("audit options");
            if(Scope=="headers"){
                if(Input==null)File.Copy(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"data","GrinSight-Mainnet-4134220.gsz"),tmp("input.gsz"));
                CheckInputHeader();
                return;
            }
            if(Input==null){
                var path=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"data");
                File.Copy(Path.Combine(path,"base62.gskpoint"),tmp("input.gskpoint"));
                if(Pair)File.Copy(Path.Combine(path,"base62.gspoint"),tmp("input.gsz"));
            }
            if(Call(exe,"--audit-kernels input.gskpoint"+(Pair?" input.gsz":""),false)!=0 ||
               Get("kernel_verified","sha256")!=Hash(tmp("input.gskpoint")) ||
               Get("kernel_verified","paired")!=Pair.ToString())throw new InvalidDataException("point verification failed");
            if(Pair)CheckInputHeader();
            return;
        }
        int rc=Call(exe,(Target==0?Count.ToString():"--height="+Target)+" "+selected+" "+Mode+" "+Scope,false);
        if(Get("device","device")!=selected && rc==0)throw new InvalidDataException("unexpected device");
        if(rc!=0 || !rows.ContainsKey("result"))throw new InvalidDataException("worker exit "+rc);
        long height=H(Get("result","height"));
        long start=H(Get("base","height"));
        bool resumed=rows.ContainsKey("checkpoint");
        bool scratch=Genesis && !resumed;
        int batchCount=Count;
        if(Target>0){
            long from=H(Get("plan","height"));
            if(height!=Target || H(Get("plan","target"))!=Target || Get("plan","mode")!=Mode ||
                (Genesis?from!=0:from<62) || start!=(resumed?H(Get("checkpoint","height")):from) ||
                height-start<1 || height-start>64) throw new InvalidDataException("unexpected target");
            batchCount=(int)(height-start);
        }
        if(Get("base","mode")!=(resumed?"custom":Mode) || (scratch ?
           start!=0 || Get("base","hash")!="40adad0aec27797b48840aa9e00472015c21baea118ce7a2ff1a82c0f8f5bf82" : start<(Only?1:62)))
            throw new InvalidDataException("unexpected starting header");
        if(Only || Pair){
            if(Get("kernel_result","sha256")!=Hash(tmp("result.gskpoint")) ||
               Get("kernel_result","hash")!=Get("headers","hash") || Get("kernel_result","hash")!=Get("result","hash") ||
               H(Get("kernel_result","height"))!=height || H(Get("kernel_result","count"))<height+1 ||
               H(Get("headers","count"))!=batchCount || H(Get("headers","last"))!=height || height!=start+batchCount ||
               H(Get("headers","first"))!=start+1 || Get("headers","source")!="Grin Mainnet P2P" ||
               (Pair && (Get("kernel_verified","paired")!="True" || Get("kernel_verified","sha256")!=Get("kernel_result","sha256"))))
               throw new InvalidDataException("kernel endpoint mismatch");
            if(Only)return;
        }
        int parts=scratch?2:1, seen=0;
        foreach(var row in log) {
            if(V(row,"event")!="leaf_done")continue;
            long first=start+seen*batchCount/parts+1;
            if(H(V(row,"part"))!=++seen || H(V(row,"first"))!=first ||
               H(V(row,"last"))!=start+seen*batchCount/parts || V(row,"receipt_sha256").Length!=64)
                throw new InvalidDataException("unexpected proof range");
        }
        if(!rows.ContainsKey("fetch") || Get("headers","source")!="Grin Mainnet P2P" ||
            H(Get("headers","count"))!=batchCount || H(Get("headers","last"))!=height ||
            H(Get("headers","first"))!=height-batchCount+1 ||
            height!=start+batchCount || seen!=parts || !rows.ContainsKey("join") || !rows.ContainsKey("verify") ||
            Get("result","hash")!=Get("headers","hash") || Get("result","hash").Length!=64 ||
            Get("result","sha256")!=Hash(tmp("result.gspoint")))throw new InvalidDataException("unexpected result");
    }
    void Save() {
        Stop.Token.ThrowIfCancellationRequested();
        Phase="output";
        string folder=Path.GetFullPath(Output);
        if(folder.StartsWith(@"\\"))throw new IOException("select a local folder");
        Directory.CreateDirectory(folder);
        string stem="GrinSight-Mainnet-"+Get("result","height");
        string part=Path.Combine(folder,".gszkr-"+Guid.NewGuid().ToString("N")+".partial");
        string ext=Only?".gskpoint":".gspoint";
        bool mine=false;
        try {
            using(var input=File.OpenRead(tmp("result"+ext)))
            using(var output=new FileStream(part,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                mine=true;input.CopyTo(output);output.Flush(true);
            }
            if(Hash(part)!=Get("result","sha256"))throw new IOException("copy mismatch");
            Stop.Token.ThrowIfCancellationRequested();
            for(int j=0;j<9999;j++){
                string path=Path.Combine(folder,stem+(j==0?"":"-"+(j+1))+ext);
                string sibling=Path.ChangeExtension(path,".gskpoint");
                if(Pair && File.Exists(sibling))continue;
                if(File.Exists(path) || File.Exists(path+".json"))continue;
                try {File.Move(part,path);}
                catch(IOException) {if(File.Exists(path))continue;throw;}
                mine=false;
                if(Pair){
                    bool created=false;
                    try{
                        using(var input=File.OpenRead(tmp("result.gskpoint")))
                        using(var output=new FileStream(sibling,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                            created=true;input.CopyTo(output);output.Flush(true);
                        }
                        if(Hash(sibling)!=Get("kernel_result","sha256"))throw new IOException("kernel copy mismatch");
                    }catch{
                        if(created)File.Delete(sibling);
                        File.Delete(path);
                        throw;
                    }
                    Send("kernel_saved",new Row{{"event","kernel_saved"},{"file",Path.GetFileName(sibling)}});
                }
                Saved=path;
                Send("saved",new Row{{"event","saved"},{"file",Path.GetFileName(path)}});
                return;
            }
            throw new IOException("select a different directory");
        } finally {if(mine)File.Delete(part);}
    }

    void CheckInputHeader(){
        Mark("node");
        var rc=Call(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"runtime/check.exe"),"--json input.gsz --offline",true);
        string hash=Get("node_started","hash");
        long height=H(Get("node_started","height"));
        if(rc!=2 || Get("node_done","status")!="offline" || Get("node_started","peers")!="0" ||
           Get("node_input","sha256")!=Hash(tmp("input.gsz")) || Get("node_input","chain")!="Grin Mainnet" ||
           height<62 || height!=H(Get("node_proof","height")) || hash.Length!=64 || hash!=Get("node_proof","hash") ||
           Get("node_proof","root").Length!=64 || Get("node_proof","work")!=Get("node_started","work") ||
           Pair && (Get("kernel_verified","hash")!=hash || height!=H(Get("kernel_verified","height"))))
            throw new InvalidDataException("header proof or offline node start mismatch");
    }

    int Check() {
        Mark("node");
        var rc=Call(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"runtime/check.exe"),"--json result.gspoint"+(Online?"":" --offline"),true);
        if(Get("node_input","sha256")!=Get("result","sha256") ||
           Get("node_input","image")!=Get("result","image") ||
           Get("node_proof","root")!=Get("result","root") ||
           Get("node_started","peers")!="0" ||
           Get("node_started","height")!=Get("result","height") ||
           Get("node_started","hash")!=Get("result","hash") ||
           Get("node_started","work")!=Get("node_proof","work"))
            throw new InvalidDataException("node start mismatch");
        if(rc==0 && Online && Get("node_done","status")=="live" &&
           H(Get("node_successor","height"))==H(Get("result","height"))+1 &&
           Get("node_successor","prev_hash")==Get("result","hash") &&
           Get("node_successor","prev_root")==Get("result","root"))return 0;
        if(rc==2 && !Online && Get("node_done","status")=="offline")return 0;
        if(rc==2 && Online && Get("node_done","status")=="incomplete")return 2;
        throw new InvalidDataException("node exit "+rc);
    }

    internal int Run() {
        bool created=false;
        int status=1;
        try {
            if(Directory.Exists(job))throw new IOException();
            Directory.CreateDirectory(job);created=true;
            if((File.GetAttributes(job)&FileAttributes.ReparsePoint)!=0)throw new IOException();
            Send("begin",new Row{{"event","begin"},{"utc",DateTime.UtcNow.ToString("o")},{"version","0.4.3"},{"scope",Scope},
                {"target",Target},{"headers",Audit || Tip || Target>0?0:Count},{"operation",Tip?"tip":Audit?"check":"prove"},{"source",Mode},{"network_check",Online}});
            Proof();
            // Persist the verified point even if network confirmation later times out.
            if(Audit || Tip)status=0;
            else {Save();status=Only?0:Check();}
        } catch(OperationCanceledException){status=3;}
        catch(Exception e) {if(Detail=="")Detail=e.Message;}
        finally {
            foreach(var held in locked)held.Dispose();
            if(created) {
                bool removed=false;
                for(int i=0; i<12 && !removed; ++i) {
                    try {
                        if((File.GetAttributes(job)&FileAttributes.ReparsePoint)!=0)break;
                        Directory.Delete(job,true);removed=true;
                    } catch(DirectoryNotFoundException){removed=true;}
                    catch(IOException){Thread.Sleep(200);}
                    catch(UnauthorizedAccessException){Thread.Sleep(200);}
                }
                if(!removed)Mark("cleanup_warning");
            }
        }
        Send("finish",new Row{{"event","finish"},{"phase",Phase},{"code",status},{"saved",Saved!=null}});
        if(Saved!=null) {
            try {
                using(var f=new FileStream(Saved+".json",FileMode.CreateNew,FileAccess.Write,FileShare.None))
                using(var writer=new StreamWriter(f,new UTF8Encoding(false))) {
                    writer.WriteLine("[");
                    for(int i=0;i<log.Count;++i)writer.WriteLine("  "+json.Serialize(log[i])+(i+1<log.Count?",":""));
                    writer.WriteLine("]");
                }
            } catch(Exception) { Mark("report_warning"); }
        }
        return status;
    }
    internal static int Command(string[] args) {
        var f=new Flow();
        if(args.Length>=6 && args[5].StartsWith("--scope=")){
            f.Scope=args[5].Substring(8);
            var a=new List<string>(args);a.RemoveAt(5);args=a.ToArray();
        }
        if(args.Length<4 || args.Length>6)return 64;
        if(args[2]=="tip")f.Tip=true;
        else if(args[2].StartsWith("--height=")){
            if(!long.TryParse(args[2].Substring(9),out f.Target) || f.Target<62)return 64;
        }
        else if(args[2]=="check"){f.Audit=true;f.Count=1;}
        else if(!int.TryParse(args[2],out f.Count))return 64;
        f.Output=args[1];
        f.Device=args[3];
        f.Online=args.Length>=5 && args[4]=="live";
        if(args.Length>=5 && !f.Online && args[4]!="local")return 64;
        if(args.Length==6) {
            if(args[5]=="--genesis")f.Genesis=true;
            else f.Input=args[5];
        }
        if(!f.Valid() || f.Audit && (f.Genesis || f.Online))return 64;
        f.Update=(key,row)=>Console.WriteLine(f.json.Serialize(row));
        return f.Run();
    }
}
