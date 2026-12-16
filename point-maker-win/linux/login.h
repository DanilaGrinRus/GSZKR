// SPDX-License-Identifier: Apache-2.0
// XDG desktop session, scoped to the current user and this checkout.
#include <glib/gstdio.h>
static GtkWidget *login_check;
static gchar *app_path,*login_path;
static int login_mode=-1; /* bit 0 DHT, bit 1 CPU. -1 off, -2 conflict. */
static gboolean changing_login,from_login;
static gboolean confirm_internet(gboolean login){
    GtkWidget *d=gtk_message_dialog_new(GTK_WINDOW(win),GTK_DIALOG_MODAL,GTK_MESSAGE_QUESTION,GTK_BUTTONS_YES_NO,
        "%s",login?T("Объявлять адрес в Mainline DHT при каждом входе?","Announce on Mainline DHT at every sign-in?"):
        T("Объявить адрес в Mainline DHT?","Announce on Mainline DHT?"));
    gtk_message_dialog_format_secondary_text(GTK_MESSAGE_DIALOG(d),"%s",
        T("Участники увидят публичный IP и порт. Любой, кому доступен TCP 19451, сможет скачать доказательства.",
          "Participants see your public IP and port. Anyone who can reach TCP 19451 can download proofs."));
    gtk_dialog_set_default_response(GTK_DIALOG(d),GTK_RESPONSE_NO);
    gboolean yes=gtk_dialog_run(GTK_DIALOG(d))==GTK_RESPONSE_YES;
    gtk_widget_destroy(d);
    return yes;
}
static gchar *login_entry(int mode){
    if(!g_path_is_absolute(app_path)||!g_utf8_validate(app_path,-1,NULL)||strpbrk(app_path,"\r\n"))return NULL;
    g_autoptr(GString) text=g_string_new("\"");
    for(const char *s=app_path;*s;++s){
        if(strchr("\\\"$`",*s))g_string_append_c(text,'\\');
        if(*s=='%')g_string_append_c(text,'%');
        g_string_append_c(text,*s);
    }
    g_string_append_printf(text,"\" --login-node %s %s",mode&1?"internet":"lan",mode&2?"cpu":"auto");
    g_autoptr(GKeyFile) entry=g_key_file_new();
    g_key_file_set_string(entry,"Desktop Entry","Type","Application");
    g_key_file_set_string(entry,"Desktop Entry","Name","GSZKR Point Maker");
    g_key_file_set_string(entry,"Desktop Entry","Exec",text->str);
    g_key_file_set_boolean(entry,"Desktop Entry","Terminal",FALSE);
    return g_key_file_to_data(entry,NULL,NULL);
}
static int read_login(void){
    g_autofree gchar *raw=NULL;
    gsize len=0;
    if(g_file_test(login_path,G_FILE_TEST_IS_SYMLINK))return -2;
    if(!g_file_test(login_path,G_FILE_TEST_EXISTS))return -1;
    if(!g_file_test(login_path,G_FILE_TEST_IS_REGULAR)||!g_file_get_contents(login_path,&raw,&len,NULL))return -2;
    for(int i=0;i<4;i++){
        g_autofree gchar *expected=login_entry(i);
        if(expected&&len==strlen(expected)&&!memcmp(expected,raw,len))return i;
    }
    return -2;
}
static gboolean set_login(int mode){
    int old=read_login();
    if(old==-2 || (old>=0 && mode>=0))return FALSE;
    if(mode<0)return old==-1 || g_unlink(login_path)==0;
    g_autofree gchar *parent=g_path_get_dirname(login_path);
    g_autofree gchar *data=login_entry(mode);
    if(!data||g_mkdir_with_parents(parent,0700))return FALSE;
    g_autoptr(GFile) file=g_file_new_for_path(login_path);
    g_autoptr(GFileOutputStream) stream=g_file_create(file,G_FILE_CREATE_PRIVATE,NULL,NULL);
    if(!stream)return FALSE;
    gboolean ok=g_output_stream_write_all(G_OUTPUT_STREAM(stream),data,strlen(data),NULL,NULL,NULL);
    gboolean closed=g_output_stream_close(G_OUTPUT_STREAM(stream),NULL,NULL);
    if(!ok||!closed){g_file_delete(file,NULL,NULL);return FALSE;}
    return read_login()==mode;
}
static void render_login(void){
    changing_login=TRUE;
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(login_check),login_mode>=0);
    gtk_widget_set_sensitive(login_check,login_mode!=-2);
    if(login_mode==-2)BTN(login_check,T("Проверьте запись GSZKR в автозапуске","Check GSZKR in desktop autostart"));
    else{
        g_autofree gchar *msg=g_strdup_printf("%s%s%s%s",T("Запускать узел при входе в систему","Start node at sign-in"),
            login_mode>=0?"   ·   ":"",login_mode<0?"":login_mode&1?T("Интернет","Internet"):"LAN",
            login_mode<0?"":login_mode&2?" · CPU":T(" · Авто"," · Auto"));
        BTN(login_check,msg);
    }
    gtk_widget_set_tooltip_text(login_check,T("Запускает узел в видимом окне. Чтобы изменить настройки запуска, снимите галочку и включите её заново.",
        "Opens the node window at sign-in. Uncheck and check again to change the network or device."));
    changing_login=FALSE;
}
static void on_login(GtkToggleButton *check,gpointer unused){
    if(changing_login)return;
    int mode=gtk_toggle_button_get_active(check)?
        ((gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(public_node))?1:0)|(ACTIVE(device)==1?2:0)):-1;
    if(mode>=0 && (mode&1) && !confirm_internet(TRUE)){render_login();return;}
    if(!set_login(mode))LABEL(status,T("Не удалось изменить автозапуск","Could not update desktop autostart"));
    login_mode=read_login();
    render_login();
}
#ifdef QA
static int login_test(void){
    if(read_login()!=-1)return 1;
    for(int i=0;i<4;i++){
        if(!set_login(i)||read_login()!=i||set_login(i))return 2;
        if(!set_login(-1)||read_login()!=-1)return 3;
    }
    return 0;
}
#endif
