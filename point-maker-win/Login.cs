// SPDX-License-Identifier: Apache-2.0
// An optional, visible shortcut in the current user's Startup folder.
// No service or background task. The shortcut opens the normal node window.
using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;

internal sealed partial class Maker {
    const string LoginMarker="GSZKR Point Maker / Grin Mainnet proof node";
    static readonly string AppPath=Assembly.GetExecutingAssembly().Location;
    static string LoginFile() {
#if QA
        return Path.Combine(Path.GetDirectoryName(AppPath),"Login-Test.lnk");
#else
        var root=Environment.GetFolderPath(Environment.SpecialFolder.Startup);
        if(String.IsNullOrWhiteSpace(root)||!Path.IsPathRooted(root))throw new IOException();
        return Path.Combine(root,"GSZKR Point Maker.lnk");
#endif
    }
    static string LoginCommand(bool internet,bool processor) {
        return "--login-node "+(internet?"internet":"lan")+(processor?" cpu":" auto");
    }
    // An empty setting means disabled. Leave unrelated entries untouched.
    static string Shortcut(string setting) {
        var path=LoginFile();
        bool exists=File.Exists(path);
        if(!exists && String.IsNullOrEmpty(setting))return "";
        if(exists && (File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new IOException();
        dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell",true));
        dynamic link=null;
        try {
            link=shell.CreateShortcut(path);
            string current="";
            if(exists) {
                if((string)link.Description!=LoginMarker ||
                   !String.Equals((string)link.TargetPath,AppPath,StringComparison.OrdinalIgnoreCase))
                    throw new IOException("Different startup shortcut");
                current=(string)link.Arguments;
                if(current!=LoginCommand(false,false)&&current!=LoginCommand(false,true)&&
                   current!=LoginCommand(true,false)&&current!=LoginCommand(true,true))throw new IOException();
            }
            if(setting==null)return current;
            if(setting=="") {
                if(exists)File.Delete(path);
                return "";
            }
            if(exists)throw new IOException();
            link.TargetPath=AppPath;
            link.Arguments=setting;
            link.WorkingDirectory=Path.GetDirectoryName(AppPath);
            link.Description=LoginMarker;
            link.Save();
            return setting;
        } finally {
            if(link!=null)Marshal.FinalReleaseComObject(link);
            Marshal.FinalReleaseComObject(shell);
        }
    }
    string login="";
    CheckBox StartupBox {get{return F<CheckBox>("StartupBox");}}
    void LoadLogin(){
        try{login=Shortcut(null);}
        catch{login="";StartupBox.IsEnabled=false;}
        StartupBox.IsChecked=login!="";
    }
    void RenderLogin() {
        if(!StartupBox.IsEnabled) {
            StartupBox.Content=L("Проверьте ярлык GSZKR в папке «Автозагрузка»","Check the GSZKR shortcut in Startup");
            return;
        }
        string selected=login==""?LoginCommand(publicNode,cpu):login;
        string mode=(selected.Contains("internet")?L("Интернет","Internet"):"LAN")+" · "+(selected.EndsWith("cpu")?"CPU":L("Авто","Auto"));
        StartupBox.Content=L("Запускать узел при входе в Windows","Start node at Windows sign-in")+"   ·   "+mode;
        StartupBox.ToolTip=L("Запустит обновление и раздачу в видимом окне. Чтобы сменить настройки входа, снимите галочку и включите её заново.",
            "Starts updating and sharing in a visible window. Uncheck and check again to save a different network or device.");
    }
    void LoginClicked(){
        bool enable=StartupBox.IsChecked==true;
        if(enable && publicNode && !AllowInternet(true)){StartupBox.IsChecked=false;return;}
        try {
            var expected=enable?LoginCommand(publicNode,cpu):"";
            Shortcut(expected);
            if(Shortcut(null)!=expected)throw new IOException();
        } catch {
            Notice(L("Не удалось изменить ярлык GSZKR в папке «Автозагрузка».","Could not change the GSZKR shortcut in Startup."));
        }
        LoadLogin();RenderLogin();
    }
    bool AllowInternet(bool onLogin) {
        return MessageBox.Show(win,L(
            "Узел объявит публичный IP и порт в Mainline DHT. Любой, кому доступен TCP 19451, сможет скачать доказательства. Разрешить ",
            "The node will announce your public IP and port on Mainline DHT. Anyone who can reach TCP 19451 can download proofs. Allow this ")+
            (onLogin?L("при каждом входе в Windows?","at every Windows sign-in?"):L("на этот запуск?","for this run?")),
            "GSZKR · Internet",MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)==MessageBoxResult.Yes;
    }
#if QA
    static int LoginTest() {
        if(File.Exists(LoginFile()))return 1;
        foreach(bool net in new[]{false,true})foreach(bool proc in new[]{false,true}){
            string command=LoginCommand(net,proc);
            Shortcut(command);
            if(Shortcut(null)!=command)return 2;
            Shortcut("");
            if(File.Exists(LoginFile()))return 3;
        }
        return 0;
    }
#endif
}
