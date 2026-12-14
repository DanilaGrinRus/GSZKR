// SPDX-License-Identifier: Apache-2.0
#include <gtk/gtk.h>
#include <signal.h>
#include <unistd.h>
#include <string.h>
#include <locale.h>
#include "driver.h"

static GtkWidget *win,*inputs,*mode,*amount,*device,*choose,*base,*caption,*online,*start,*more,*status,*range,*folder,*brand,*first,*height,*node,*progress,*lang,*title,*hint,*traffic,*sizes;
static GSubprocess *child;
static GDataInputStream *lines;
static gchar *driver,*output,*custom,*saved;
static gboolean ru,busy,closing,stopping,successor;
static const int heights[]={62,64,80,96,128,256}, increments[]={1,4,8,16,32,64};
#define T(r,e) (ru ? (r) : (e))
#define LABEL(w,s) gtk_label_set_text(GTK_LABEL(w),(s))
#define BTN(w,s) gtk_button_set_label(GTK_BUTTON(w),(s))
#define ACTIVE(w) gtk_combo_box_get_active(GTK_COMBO_BOX(w))
#define SELECT(w,n) gtk_combo_box_set_active(GTK_COMBO_BOX(w),(n))
static gchar *grouped(guint64 x){
    gchar digits[32];
    int len=g_snprintf(digits,sizeof digits,"%" G_GUINT64_FORMAT,x);
    GString *formatted=g_string_new(NULL);
    for(int i=0;i<len;i++){
        if(i && (len-i)%3==0)g_string_append(formatted," ");
        g_string_append_c(formatted,digits[i]);
    }
    return g_string_free(formatted,FALSE);
}
static gchar *byte_count(const gchar *s){
    guint64 n=g_ascii_strtoull(s,NULL,10);
    gboolean few=n%10>=2 && n%10<=4 && (n%100<12 || n%100>14);
    g_autofree gchar *number=grouped(n);
    return g_strdup_printf("%s %s",number,T(few?"байта":"байт",n==1?"byte":"bytes"));
}
static gchar *span(guint64 a,guint64 b){
    g_autofree gchar *first_text=grouped(a);
    g_autofree gchar *last_text=grouped(b);
    return a==b ? g_strdup(first_text) : g_strdup_printf("%s–%s",first_text,last_text);
}
static gboolean scratch(void){return ACTIVE(mode)==1;}
static int count(void){int i=ACTIVE(amount);return (scratch()?heights:increments)[i<0?0:i];}
static void show_saved(void){
    gtk_widget_set_visible(more,saved && !busy);
    gtk_widget_set_sensitive(inputs,!busy);gtk_widget_set_sensitive(lang,!busy);
    gtk_widget_set_sensitive(start,!stopping);
    BTN(start,busy?T("Остановить","Stop"):T("Создать точку","Create point"));
}
static void refresh(void){
    if(busy)return;
    g_clear_pointer(&saved,g_free);
    gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(progress),0);
    gtk_widget_set_visible(choose,!scratch());
    LABEL(caption,scratch()?T("Целевая высота","Target height"):T("Сколько блоков добавить","Blocks to add"));
    LABEL(base,scratch()?"Grin Mainnet   /   Genesis   /   0":custom?custom:"Grin Mainnet   /   4 134 220");
    gchar *desc;
    if(!scratch() && custom)desc=g_strdup(T("Высота определится после проверки файла.","Height follows file verification."));
    else {
        int h=scratch()?0:4134220;
        g_autofree gchar *requested=span(h+1,h+count());
        desc=g_strdup_printf(T("Загрузка из Grin Mainnet    ·    %s","Download from Grin Mainnet    ·    %s"),requested);
    }
    LABEL(range,desc);g_free(desc);
    gtk_widget_hide(traffic);gtk_widget_hide(sizes);
    LABEL(status,T("Готово к расчёту","Ready to prove"));
    LABEL(hint,scratch()?T("Готовая точка не требуется. На CPU расчёт может занять несколько часов.","No starting point required. Allow hours on CPU."):T("Заголовки загрузятся у пиров. Доказательство рассчитает ваш компьютер.","Peers provide the headers. Your computer proves them locally."));
    LABEL(first,scratch()?"0":custom?"—":"4 134 220");
    desc=scratch()||!custom?grouped((scratch()?0:4134220)+count()):g_strdup("—");
    LABEL(height,desc);g_free(desc);LABEL(node,"—");show_saved();
}
static void combo(GtkWidget *w,const gchar *a,const gchar *b){
    int n=MAX(0,ACTIVE(w));
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(w));
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(w),a);
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(w),b);
    SELECT(w,n);
}
static void changed(void){
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(amount));
    for(int i=0;i<6;i++){
        gchar *val=g_strdup_printf(scratch()?"%d":"+%d",scratch()?heights[i]:increments[i]);
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(amount),val);g_free(val);
    }
    SELECT(amount,0);refresh();
}
static GtkWidget *metrics[3];
static void render(void){
    int i=MAX(0,ACTIVE(amount));
    BTN(lang,ru?"EN":"RU");
    LABEL(title,T("Создать точку истории","Create a history point"));
    combo(mode,T("Продлить точку","Extend a point"),T("С нуля","From genesis"));
    combo(device,T("Авто · GPU / CPU","Auto · GPU / CPU"),T("Только CPU","CPU only"));
    BTN(choose,T("Своя точка","Choose point"));
    BTN(online,T("После расчёта проверить следующий заголовок в Mainnet","Check the next header on Mainnet after proving"));
    BTN(folder,T("Открыть папку","Open folder"));BTN(more,T("Продлить результат","Extend result"));
    LABEL(metrics[0],T("Исходная высота","Starting height"));LABEL(metrics[1],T("Новая точка","New point"));LABEL(metrics[2],T("Старт ноды","Node start"));
    changed();SELECT(amount,i);refresh();
}
static void toggle(void){ru=!ru;render();}
static void browse(void){
    GtkWidget *d=gtk_file_chooser_dialog_new("Grin Mainnet",GTK_WINDOW(win),GTK_FILE_CHOOSER_ACTION_OPEN,
        T("Отмена","Cancel"),GTK_RESPONSE_CANCEL,T("Встроенная","Use sample"),1,T("Выбрать","Open"),GTK_RESPONSE_ACCEPT,NULL);
    GtkFileFilter *filter=gtk_file_filter_new();gtk_file_filter_add_pattern(filter,"*.gspoint");gtk_file_filter_add_pattern(filter,"*.gsz");
    gtk_file_chooser_add_filter(GTK_FILE_CHOOSER(d),filter);
    int rc=gtk_dialog_run(GTK_DIALOG(d));
    if(rc==GTK_RESPONSE_ACCEPT||rc==1){
        g_clear_pointer(&custom,g_free);
        if(rc==GTK_RESPONSE_ACCEPT)custom=gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(d));
        refresh();
    }
    gtk_widget_destroy(d);
}
static void extend(void){
    if(!saved)return;
    g_free(custom);custom=g_build_filename(output,saved,NULL);
    SELECT(mode,0);SELECT(amount,0);refresh();
}
static void open_folder(void){
    if(g_mkdir_with_parents(output,0700)){LABEL(status,T("Папка недоступна","Cannot create folder"));return;}
    gchar *uri=g_filename_to_uri(output,NULL,NULL);
    if(!uri||!gtk_show_uri_on_window(GTK_WINDOW(win),uri,GDK_CURRENT_TIME,NULL))LABEL(hint,output);
    g_free(uri);
}
static void update_line(const gchar *line){
    gchar **v=g_strsplit(line,"\t",13);
    if(g_strv_length(v)==13){
        const gchar *msg=NULL;gdouble weight=0;
        guint64 h=g_ascii_strtoull(v[1],NULL,10);
        g_autofree gchar *current=grouped(h);
        if(!strcmp(v[0],"device"))LABEL(hint,!strcmp(v[4],"cuda")?"NVIDIA CUDA   ·   RISC Zero 3.1.0":"CPU   ·   RISC Zero 3.1.0");
        if(!strcmp(v[0],"base")){
            LABEL(first,current);gchar *goal=grouped(h+count());
            LABEL(height,goal);g_free(goal);
        }
        if(!strcmp(v[0],"fetch")||!strcmp(v[0],"batch")){
            g_autofree gchar *r=span(g_ascii_strtoull(v[2],NULL,10),g_ascii_strtoull(v[3],NULL,10));
            gchar *s=g_strdup_printf("%s    ·    %s",!strcmp(v[0],"fetch")?T("Загрузка","Downloading"):T("Расчёт","Proving"),r);
            LABEL(range,s);g_free(s);
            msg=!strcmp(v[0],"fetch")?T("Загрузка заголовков…","Downloading headers…"):T("Строим доказательство…","Proving locally…");
            weight=!strcmp(v[0],"fetch")?.18:(scratch()&&strcmp(v[2],"1"))?.50:.32;
        }
        if(!strcmp(v[0],"headers") && *v[7]){
            const gboolean single=!strcmp(v[2],v[3]);
            g_autofree gchar *blocks=span(g_ascii_strtoull(v[2],NULL,10),g_ascii_strtoull(v[3],NULL,10));
            g_autofree gchar *used=byte_count(v[8]);
            g_autofree gchar *rx=byte_count(v[9]);
            g_autofree gchar *tx=byte_count(v[10]);
            g_autofree gchar *total=byte_count(v[11]);
            gchar *peer=g_strdup_printf("%s  %s    ·    %s %s    ·    %s — %s",T("Пир","Peer"),v[7],
                single?T("Блок","Block"):T("Блоки","Blocks"),blocks,single?T("Вес заголовка","Header size"):T("Вес заголовков","Combined header size"),used);
            gchar *io=g_strdup_printf(T("От пира  %s    ·    Отправлено пиру  %s    ·    Все пиры ↓↑  %s%s",
                                        "From peer  %s    ·    To peer  %s    ·    All peers ↓↑  %s%s"),
                                      rx,tx,!strcmp(v[12],"true")?"":"≥ ",total);
            LABEL(traffic,peer); LABEL(sizes,io);
            gtk_widget_set_tooltip_text(sizes,T("Трафик Grin P2P при загрузке заголовков. Без DNS, TCP/IP и последующей проверки нодой.",
                                               "Grin P2P header traffic. Excludes DNS, TCP/IP and the later node check."));
            gtk_widget_show(traffic);gtk_widget_show(sizes);
            g_free(peer);g_free(io);
        }
        if(!strcmp(v[0],"join")){msg=T("Объединяем доказательства…","Joining proofs…");weight=.68;}
        if(!strcmp(v[0],"verify")){msg=T("Проверяем результат…","Verifying point…");weight=.76;}
        if(!strcmp(v[0],"saved")){LABEL(range,T("Grin Mainnet    ·    Точка сохранена","Grin Mainnet    ·    Point saved"));saved=g_strdup(v[5]);LABEL(hint,saved);msg=T("Проверяем старт ноды…","Checking node start…");weight=.84;}
        if(!strcmp(v[0],"node_started")){LABEL(node,current);msg=T("Старт ноды совпал","Node start matched");weight=.92;}
        if(!strcmp(v[0],"node_successor")){
            gchar *s=g_strdup_printf(T("Принят заголовок %s","Accepted header %s"),current);LABEL(hint,s);g_free(s);successor=TRUE;
        }
        if(msg&&!stopping){LABEL(status,msg);gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(progress),weight);}
    }
    g_strfreev(v);
}
static void receive(GObject *source,GAsyncResult *res,gpointer unused){
    gchar *line=g_data_input_stream_read_line_finish_utf8(lines,res,NULL,NULL);
    if(!line){
        gboolean ok=g_subprocess_wait_check(child,NULL,NULL);
        int code=g_subprocess_get_if_exited(child)?g_subprocess_get_exit_status(child):1;
        if(ok) LABEL(status,successor?T("Точка создана и проверена в Mainnet","Point created and checked on Mainnet"):T("Старт ноды подтверждён","Node start verified"));
        else if(code==2)LABEL(status,T("Старт совпал. Нет ответа от пиров","Start verified. Next header unconfirmed"));
        else if(stopping)LABEL(status,T("Остановлено","Stopped"));
        else LABEL(status,saved?T("Точка сохранена. Проверка прервана","Point saved. Check incomplete"):T("Расчёт не завершён. Проверьте комплект и доступ к сети","Check the package and network connection"));
        if(!successor||!ok)LABEL(hint,saved?saved:output);
        gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(progress),ok?1:0);
        busy=stopping=FALSE;g_clear_object(&lines);g_clear_object(&child);show_saved();
        if(closing)gtk_main_quit();
        return;
    }
    update_line(line);g_free(line);
    g_data_input_stream_read_line_async(lines,G_PRIORITY_DEFAULT,NULL,receive,NULL);
}
static gboolean trusted(void){
    gchar *data=NULL;gsize len;
    if(!g_file_get_contents(driver,&data,&len,NULL))return FALSE;
    gchar *s=g_compute_checksum_for_data(G_CHECKSUM_SHA256,(guchar*)data,len);
    gboolean ok=!strcmp(s,DRIVER_SHA);g_free(data);g_free(s);return ok;
}
static void run(void){
    if(busy){
        stopping=TRUE;show_saved();LABEL(status,T("Завершение…","Stopping…"));g_subprocess_send_signal(child,SIGTERM);return;
    }
    refresh();
    if(!trusted()){LABEL(status,T("Проверьте папку runtime","Check the runtime folder"));return;}
    gchar *n=g_strdup_printf("%d",count());
    child=g_subprocess_new(G_SUBPROCESS_FLAGS_STDOUT_PIPE,NULL,driver,"--gui",output,n,ACTIVE(device)==1?"cpu":"auto",
        gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(online))?"live":"local",scratch()?"--genesis":custom,NULL);
    g_free(n);
    if(!child){LABEL(status,T("Не удалось запустить расчёт","Cannot start worker"));return;}
    busy=TRUE;successor=FALSE;show_saved();LABEL(status,T("Сверяем файлы…","Checking files…"));
    lines=g_data_input_stream_new(g_subprocess_get_stdout_pipe(child));
    g_data_input_stream_read_line_async(lines,G_PRIORITY_DEFAULT,NULL,receive,NULL);
}
static gboolean close_window(GtkWidget *w,GdkEvent *e,gpointer unused){
    if(!busy)return FALSE;
    closing=TRUE;if(!stopping)run();return TRUE;
}
static GtkWidget *add(GtkWidget *parent,GtkWidget *w,const gchar *name,gboolean expand){
    if(name)gtk_widget_set_name(w,name);
    gtk_box_pack_start(GTK_BOX(parent),w,expand,expand,0);return w;
}
static GtkWidget *box(GtkWidget *p,gboolean row,int gap,const gchar *name,gboolean expand){
    return add(p,gtk_box_new(row?GTK_ORIENTATION_HORIZONTAL:GTK_ORIENTATION_VERTICAL,gap),name,expand);
}
static GtkWidget *label(GtkWidget *p,const gchar *s,const gchar *name,gboolean expand){
    GtkWidget *w=add(p,gtk_label_new(s),name,expand);gtk_label_set_xalign(GTK_LABEL(w),0);return w;
}
static GtkWidget *button(GtkWidget *p,const gchar *name,GCallback fn){
    GtkWidget *w=add(p,gtk_button_new(),name,FALSE);g_signal_connect(w,"clicked",fn,NULL);return w;
}
int main(int argc,char **argv){
    gchar *self=g_file_read_link("/proc/self/exe",NULL);if(!self)return 1;
    gchar *root=g_path_get_dirname(self);driver=g_build_filename(root,"runtime","point-driver",NULL);
    if(argc>1&&!strcmp(argv[1],"--json")){
        if(!trusted())return 1;
        argv[0]=driver;execv(driver,argv);return 1;
    }
    if(!gtk_init_check(&argc,&argv)){fputs("Use --json OUTPUT COUNT auto|cpu|cuda live|local [--genesis|POINT]\n",stderr);return 64;}
    ru=g_str_has_prefix(setlocale(LC_MESSAGES,NULL),"ru");
    output=g_build_filename(g_get_user_data_dir(),"GSZKR","Points",NULL);
    if(argc==2)custom=g_canonicalize_filename(argv[1],NULL);
    GtkCssProvider *css=gtk_css_provider_new();
    gtk_css_provider_load_from_data(css,
    "window,dialog {background:#101417;} window * {font-family: Sans;color:#f3f6f7;font-size:14px;}"
    "button, combobox button {border:0;box-shadow:none;background:#283138;padding:9px 13px;border-radius:8px;text-shadow:none;}"
    "button:hover {background:#35434a;} button:disabled {opacity:.65;} #go {background:#d6f66e;color:#141a0d;}"
    "#go label{color:#141a0d;font-weight:bold;} #header{font-size:26px;font-weight:bold;} #card{background:#191f23;border:1px solid #374249;border-radius:13px;padding:17px;}"
    "#dim{color:#b0c1c8;font-size:13px;}#num{font-size:23px;font-weight:bold;} #lime{color:#d6f66e;} #brand{font-size:18px;font-weight:bold;}"
    "progress,progressbar trough{min-height:3px;border:0;background:#30393f;}progressbar progress{background:#d6f66e;}menu{background:#283138;}",-1,NULL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(),GTK_STYLE_PROVIDER(css),GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    #ifdef QA
    win=gtk_offscreen_window_new();
    #else
    win=gtk_window_new(GTK_WINDOW_TOPLEVEL);
    #endif
    gtk_window_set_title(GTK_WINDOW(win),"GSZKR   /   Point Maker");
    gtk_window_set_default_size(GTK_WINDOW(win),740,-1);gtk_container_set_border_width(GTK_CONTAINER(win),24);
    GtkWidget *v=gtk_box_new(GTK_ORIENTATION_VERTICAL,14);gtk_container_add(GTK_CONTAINER(win),v);
    GtkWidget *row=box(v,TRUE,14,NULL,FALSE);brand=label(row,"GSZKR   /   Point Maker","brand",TRUE);
    label(row,"Grin Mainnet","lime",FALSE);lang=button(row,NULL,G_CALLBACK(toggle));title=label(v,"","header",FALSE);
    inputs=box(v,FALSE,12,"card",FALSE);row=box(inputs,TRUE,10,NULL,FALSE);
    mode=add(row,gtk_combo_box_text_new(),NULL,TRUE);choose=button(row,NULL,G_CALLBACK(browse));
    base=label(inputs,"",NULL,FALSE);gtk_label_set_ellipsize(GTK_LABEL(base),PANGO_ELLIPSIZE_MIDDLE);
    row=box(inputs,TRUE,10,NULL,FALSE);caption=label(row,"","dim",TRUE);amount=add(row,gtk_combo_box_text_new(),NULL,TRUE);
    device=add(row,gtk_combo_box_text_new(),NULL,TRUE);
    online=add(inputs,gtk_check_button_new(),NULL,FALSE);gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(online),TRUE);
    GtkWidget *card=box(v,FALSE,12,"card",FALSE);
    range=label(card,"","lime",FALSE);row=box(card,TRUE,12,NULL,FALSE);gtk_box_set_homogeneous(GTK_BOX(row),TRUE);
    GtkWidget **nums[]={&first,&height,&node};
    for(int i=0;i<3;i++){GtkWidget *col=box(row,FALSE,6,NULL,TRUE);metrics[i]=label(col,"","dim",FALSE);*nums[i]=label(col,"—","num",FALSE);}
    progress=add(card,gtk_progress_bar_new(),NULL,FALSE);status=label(card,"",NULL,FALSE);
    hint=label(card,"","dim",FALSE);gtk_label_set_line_wrap(GTK_LABEL(hint),TRUE);gtk_label_set_max_width_chars(GTK_LABEL(hint),75);
    traffic=label(card,"","lime",FALSE);sizes=label(card,"","dim",FALSE);
    gtk_label_set_selectable(GTK_LABEL(traffic),TRUE);gtk_label_set_selectable(GTK_LABEL(sizes),TRUE);
    gtk_label_set_line_wrap(GTK_LABEL(traffic),TRUE);gtk_label_set_line_wrap(GTK_LABEL(sizes),TRUE);
    row=box(v,TRUE,8,NULL,FALSE);start=button(row,"go",G_CALLBACK(run));label(row,"",NULL,TRUE);
    more=button(row,NULL,G_CALLBACK(extend));folder=button(row,NULL,G_CALLBACK(open_folder));
    g_signal_connect(mode,"changed",G_CALLBACK(changed),NULL);g_signal_connect(amount,"changed",G_CALLBACK(refresh),NULL);
    g_signal_connect(device,"changed",G_CALLBACK(refresh),NULL);g_signal_connect(online,"toggled",G_CALLBACK(refresh),NULL);
    g_signal_connect(win,"delete-event",G_CALLBACK(close_window),NULL);g_signal_connect(win,"destroy",G_CALLBACK(gtk_main_quit),NULL);
    render();gtk_widget_show_all(win);refresh();
#ifdef QA
    ru=TRUE;render();
    if(argc==3 && !strcmp(argv[1],"--events")){
        gchar *events=NULL;
        if(!g_file_get_contents(argv[2],&events,NULL,NULL))return 1;
        gchar **rows=g_strsplit(events,"\n",-1);
        for(int j=0;rows[j];j++)update_line(rows[j]);
        g_strfreev(rows);g_free(events);
        if(!gtk_widget_get_visible(traffic)||!successor||!saved)return 1;
        LABEL(status,"Точка создана и проверена в Mainnet");
        gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(progress),1);show_saved();
    }else SELECT(mode,1);
    while(gtk_events_pending())gtk_main_iteration();
    GdkPixbuf *img=gtk_offscreen_window_get_pixbuf(GTK_OFFSCREEN_WINDOW(win));
    if(!img||!gdk_pixbuf_save(img,argc==3?"linux-traffic.png":"linux-genesis.png","png",NULL,NULL))return 1;
    g_object_unref(img);return 0;
#else
    gtk_main();return 0;
#endif
}
