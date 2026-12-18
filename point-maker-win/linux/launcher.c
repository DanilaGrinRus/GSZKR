// SPDX-License-Identifier: Apache-2.0
#include <gtk/gtk.h>
#include <signal.h>
#include <unistd.h>
#include <string.h>
#include <locale.h>
#include "driver.h"

static gboolean auditing,querying,absolute,tip_failed;
static GtkWidget *share,*public_node;
static GtkWidget *height_panel,*height_btn,*goal_entry,*tip_text,*reason;
static guint64 network,previous_target,plan_start,checkpoint;
static gchar *resume_file;
static guint64 goal_value(void){
    const gchar *s=gtk_entry_get_text(GTK_ENTRY(goal_entry));
    guint64 n=0;
    return g_ascii_string_to_unsigned(s,10,62,G_MAXINT64,&n,NULL)?n:0;
}
static gboolean by_height(void);
static void render_tip(void);
static GtkWidget *verify_button,*scope,*win,*inputs,*mode,*amount,*device,*choose,*base,*caption,*online,*start,*more,*status,*range,*folder,*brand,*first,*height,*node,*progress,*lang,*title,*hint,*traffic,*sizes;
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
static int proof_mode(void){return MAX(0,ACTIVE(scope));}
static const int small[]={1,2,62,64,128,256};
static int target(int i){return proof_mode()==1?small[i]:heights[i];}
static GtkWidget *metrics[3];
static gboolean scratch(void){return ACTIVE(mode)==1;}
static int count(void){int i=ACTIVE(amount);if(i<0||i>=6)i=0;return scratch()?target(i):increments[i];}
static gboolean by_height(void){return absolute && proof_mode()==2;}
static void render_tip(void){
    gtk_widget_set_visible(height_panel,proof_mode()==2);
    if(by_height() && ACTIVE(amount)!=-1)SELECT(amount,-1);
    gtk_widget_set_opacity(amount,by_height()?.65:1);
    BTN(height_btn,T("Высота","Height"));
    gtk_widget_set_name(height_btn,by_height()?"go":"height");
    gtk_widget_set_opacity(goal_entry,by_height()?1:.65);
    gtk_widget_set_sensitive(height_btn,!querying);
    if(querying)LABEL(tip_text,T("Запрашиваем высоту у пиров…","Querying Mainnet peers…"));
    else if(network>5100){
        g_autofree gchar *n=grouped(network),*target=grouped(network-5100);
        g_autofree gchar *desc=g_strdup_printf("Mainnet   %s  −  5 100  =  %s",n,target);
        LABEL(tip_text,desc);
    }else LABEL(tip_text,tip_failed?T("Нет согласия пиров. Повторите запрос.","No peer agreement. Try again."):T("Нажмите «Высота» для запроса Mainnet","Click Height to query Mainnet"));
    LABEL(reason,T("Снимок PIBD отстаёт от вершины. Отступ 5 100 блоков (≈ 85 ч) оставляет точку до снимка с запасом на реорганизации. Цель можно изменить.","A 5,100-block margin (≈85 h) places the point before the recent PIBD snapshot and allows for reorgs. You can edit the target."));
}
static void show_saved(void){
    gtk_widget_set_sensitive(share,!busy&&!querying);
    gtk_widget_set_visible(more,saved && !busy);
    gtk_widget_set_visible(verify_button,!busy && !querying && !saved && !scratch());
    gtk_widget_set_sensitive(inputs,!busy);gtk_widget_set_sensitive(lang,!busy);
    gtk_widget_set_sensitive(start,!stopping && !querying);
    BTN(start,busy?T("Остановить","Stop"):proof_mode()==2?T("Создать обе точки","Create both points"):T("Создать точку","Create point"));
}
static void refresh(void){
    if(busy)return;
    render_tip();
    g_clear_pointer(&saved,g_free);
    gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(progress),0);
    gtk_widget_set_visible(choose,!scratch());
    LABEL(metrics[1],T("Новая точка","New point"));
    LABEL(caption,scratch()?T("Целевая высота","Target height"):T("Сколько блоков добавить","Blocks to add"));
    gtk_widget_set_visible(online,proof_mode()!=1);
    LABEL(base,scratch()?"Grin Mainnet   /   Genesis   /   0":custom?custom:proof_mode()?"Grin Mainnet   /   62":"Grin Mainnet   /   4 134 220");
    gchar *desc;
    if(!scratch() && custom)desc=g_strdup(T("Высота определится после проверки файла.","Height follows file verification."));
    else {
        int h=scratch()?0:proof_mode()?62:4134220;
        g_autofree gchar *requested=span(h+1,by_height()?goal_value():(guint64)h+count());
        desc=g_strdup_printf(T("Загрузка из Grin Mainnet    ·    %s","Download from Grin Mainnet    ·    %s"),requested);
    }
    LABEL(range,desc);g_free(desc);
    gtk_widget_hide(traffic);gtk_widget_hide(sizes);
    LABEL(status,T("Готово к расчёту","Ready to prove"));
    LABEL(hint,scratch()?T("Готовая точка не требуется. На CPU расчёт может занять несколько часов.","No starting point required. Allow hours on CPU."):T("Заголовки загрузятся у пиров. Доказательство рассчитает ваш компьютер.","Peers provide the headers. Your computer proves them locally."));
    if(proof_mode())LABEL(hint,T("После блока 256 ядра загружаются у архивных пиров. На CPU выберите +1.","After block 256 kernels come from archive peers. Choose +1 on CPU."));
    LABEL(first,scratch()?"0":custom?"—":proof_mode()?"62":"4 134 220");
    desc=by_height()?(goal_value()?grouped(goal_value()):g_strdup("—")):scratch()||!custom?grouped((scratch()?0:proof_mode()?62:4134220)+count()):g_strdup("—");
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
    absolute=FALSE;
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(amount));
    for(int i=0;i<6;i++){
        gchar *val=g_strdup_printf(scratch()?"%d":"+%d",scratch()?target(i):increments[i]);
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(amount),val);g_free(val);
    }
    SELECT(amount,0);refresh();
}
static gboolean filling;
static void scope_changed(void){
    if(filling)return;
    absolute=FALSE;
    g_clear_pointer(&custom,g_free);
    changed();
    LABEL(metrics[2],proof_mode()==1?T("Ядер проверено","Kernels verified"):T("Старт ноды","Node start"));
}
#include "login.h"
static void render(void){
    render_login();
    gboolean was_absolute=absolute;
    int i=MAX(0,ACTIVE(amount));
    BTN(public_node,T("Интернет","Internet"));
    gtk_widget_set_tooltip_text(public_node,T("Включить раздачу всем на TCP 19451. Без галочки доступ только из LAN.","Serve all IPv4 interfaces on TCP 19451. Unchecked means LAN only."));
    BTN(share,T("Обновлять и раздавать","Update and share"));
    gtk_widget_set_tooltip_text(share,T("Все точки Mainnet · TCP 19451 · Расчёт может занять дни","All Mainnet proofs · TCP 19451 · Proving may take days"));
    BTN(lang,ru?"EN":"RU");
    int old=proof_mode();filling=TRUE;
    GtkComboBoxText *list=GTK_COMBO_BOX_TEXT(scope);
    gtk_combo_box_text_remove_all(list);
    gtk_combo_box_text_append_text(list,T("1   Заголовки","1   Headers"));
    gtk_combo_box_text_append_text(list,T("2   Ядра","2   Kernels"));
    gtk_combo_box_text_append_text(list,T("1 + 2   Заголовки и ядра","1 + 2   Headers and kernels"));
    SELECT(scope,old);filling=FALSE;
    LABEL(title,T("Создать точку Grin","Create a Grin point"));
    combo(mode,T("Продлить точку","Extend a point"),T("С нуля","From genesis"));
    combo(device,T("Авто · GPU / CPU","Auto · GPU / CPU"),T("Только CPU","CPU only"));
    BTN(verify_button,T("Проверить","Verify"));
    BTN(choose,T("Своя точка","Choose point"));
    BTN(online,T("После расчёта проверить следующий заголовок в Mainnet","Check the next header on Mainnet after proving"));
    BTN(folder,T("Открыть папку","Open folder"));BTN(more,T("Продлить результат","Extend result"));
    LABEL(metrics[0],T("Исходная высота","Starting height"));LABEL(metrics[1],T("Новая точка","New point"));LABEL(metrics[2],proof_mode()==1?T("Ядер проверено","Kernels verified"):T("Старт ноды","Node start"));
    changed();SELECT(amount,i);absolute=was_absolute;refresh();
}
static void toggle(void){ru=!ru;render();}
static void browse(void){
    GtkWidget *d=gtk_file_chooser_dialog_new("Grin Mainnet",GTK_WINDOW(win),GTK_FILE_CHOOSER_ACTION_OPEN,
        T("Отмена","Cancel"),GTK_RESPONSE_CANCEL,T("Встроенная","Use sample"),1,T("Выбрать","Open"),GTK_RESPONSE_ACCEPT,NULL);
    GtkFileFilter *filter=gtk_file_filter_new();if(proof_mode()==1)gtk_file_filter_add_pattern(filter,"*.gskpoint");else{gtk_file_filter_add_pattern(filter,"*.gspoint");gtk_file_filter_add_pattern(filter,"*.gsz");}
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
    absolute=FALSE;g_free(custom);custom=g_build_filename(output,saved,NULL);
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
        if(auditing && !strcmp(v[0],"node_proof")){
            LABEL(first,current);
            LABEL(height,current);
            LABEL(metrics[1],T("Высота в доказательстве","Proven height"));
        }
        if(auditing && !strcmp(v[0],"kernel_verified")){
            g_autofree gchar *k=grouped(g_ascii_strtoull(v[2],NULL,10));
            LABEL(first,current);LABEL(height,"—");LABEL(node,proof_mode()==1?k:"—");
            g_autofree gchar *verdict=g_strdup_printf(T("Высота %s   ·   Ядер %s   ·   MMR совпал","Height %s   ·   Kernels %s   ·   MMR matched"),current,k);
            LABEL(hint,h?verdict:T("Для сверки с заголовком нужна парная точка.","Use a pair to check the header binding."));
        }
        if(!strcmp(v[0],"device"))LABEL(hint,!strcmp(v[4],"cuda")?"NVIDIA CUDA   ·   RISC Zero 3.1.0":"CPU   ·   RISC Zero 3.1.0");
        if(!strcmp(v[0],"base")){
            if(!checkpoint)LABEL(first,current);
            gchar *goal=grouped(by_height()?goal_value():h+count());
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
        if(!strcmp(v[0],"plan"))plan_start=h;
        if(!strcmp(v[0],"checkpoint")){
            checkpoint=h;g_free(resume_file);
            resume_file=g_strdup_printf("%s   ·   H %s",v[5],current);
        }
        if(!strcmp(v[0],"retry"))LABEL(status,T("Повторное подключение через 22 секунды…","Reconnecting after 22 seconds…"));
        if(!strcmp(v[0],"tip")){network=h;render_tip();}
        if(!strcmp(v[0],"archive")){
            g_autofree gchar *a=g_strdup_printf("%s   ·   %s   ·   %s",T("Архивный блок","Archive block"),current,v[7]);LABEL(hint,a);
        }
        if(!strcmp(v[0],"kernel_batch")){msg=T("Проверяем ядра…","Proving kernels…");weight=.74;}
        if(!strcmp(v[0],"kernel_join")){msg=T("Объединяем доказательства ядер…","Joining kernel proofs…");weight=.79;}
        if(!strcmp(v[0],"kernel_result") && proof_mode()==1){g_autofree gchar *k=grouped(g_ascii_strtoull(v[2],NULL,10));LABEL(node,k);}
        if(!strcmp(v[0],"join")){msg=T("Объединяем доказательства…","Joining proofs…");weight=.68;}
        if(!strcmp(v[0],"verify")){msg=T("Проверяем результат…","Verifying point…");weight=.76;}
        if(!strcmp(v[0],"saved")){LABEL(range,T("Grin Mainnet    ·    Точка сохранена","Grin Mainnet    ·    Point saved"));saved=g_strdup(v[5]);LABEL(hint,saved);msg=T("Проверяем старт ноды…","Checking node start…");weight=.84;}
        if(!strcmp(v[0],"node_started")){LABEL(node,current);msg=T("Старт ноды совпал","Node start matched");weight=.92;}
        if(!strcmp(v[0],"node_successor")){
            gchar *s=g_strdup_printf(T("Принят заголовок %s","Accepted header %s"),current);LABEL(hint,s);g_free(s);successor=TRUE;
        }
        if(by_height() && !saved && goal_value()>plan_start){
            guint64 from=checkpoint?checkpoint:plan_start;
            weight=(from-plan_start+weight*MIN(64,goal_value()-from))/(goal_value()-plan_start);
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
        if(auditing && ok && proof_mode()==0){
            LABEL(status,T("Точка заголовков проверена","Header point verified"));
            LABEL(hint,T("Нода стартовала без пиров на подтверждённой высоте.","The node started at the proven height with zero peers."));
        }
        else if(auditing)LABEL(status,ok?(proof_mode()==1?T("Точка ядер проверена","Kernel point verified"):T("Обе точки проверены","Both points verified")):T("Проверка не пройдена","Verification failed"));
        else if(ok && proof_mode()==1)LABEL(status,T("Точка ядер проверена. Корень и размер MMR совпали","Kernel point verified. MMR root and size match"));
        else if(ok && proof_mode()==2)LABEL(status,T("Обе точки проверены. Нода запущена по заголовкам","Both points verified. Header-based node start confirmed"));
        else if(ok) LABEL(status,successor?T("Точка создана и проверена в Mainnet","Point created and checked on Mainnet"):T("Старт ноды подтверждён","Node start verified"));
        else if(code==2)LABEL(status,T("Старт совпал. Нет ответа от пиров","Start verified. Next header unconfirmed"));
        else if(stopping)LABEL(status,T("Остановлено","Stopped"));
        else LABEL(status,saved?T("Точка сохранена. Проверка прервана","Point saved. Check incomplete"):T("Расчёт не завершён. Проверьте комплект и доступ к сети","Check the package and network connection"));
        if(auditing && ok && proof_mode()==2)LABEL(status,T("Обе точки проверены. Старт ноды совпал","Both points verified. Node start matched"));
        if(!auditing && (!successor||!ok))LABEL(hint,saved?saved:output);
        if(!ok && !saved && resume_file)LABEL(hint,resume_file);
        if(auditing && !ok)LABEL(hint,T("Проверьте файлы и их соответствие.","Check the input files and their matching heights."));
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
static void select_amount(void){if(ACTIVE(amount)>=0){absolute=FALSE;refresh();}}
static void edit_goal(void){
    absolute=*gtk_entry_get_text(GTK_ENTRY(goal_entry))!=0;
    if(!absolute && ACTIVE(amount)==-1)SELECT(amount,0);
    refresh();
}
static void got_tip(GObject *source,GAsyncResult *res,gpointer unused){
    GSubprocess *proc=G_SUBPROCESS(source);
    g_autofree gchar *text=NULL;
    if(g_subprocess_communicate_utf8_finish(proc,res,&text,NULL,NULL) && g_subprocess_get_successful(proc)){
        g_auto(GStrv) rows=g_strsplit(text,"\n",-1);
        for(int i=0;rows[i];i++)if(g_str_has_prefix(rows[i],"tip\t"))network=g_ascii_strtoull(rows[i]+4,NULL,10);
    }
    g_object_unref(proc);
    querying=FALSE;tip_failed=network<=5100;
    if(by_height() && !tip_failed && (!*gtk_entry_get_text(GTK_ENTRY(goal_entry)) || (previous_target && goal_value()==previous_target))){
        g_autofree gchar *value=g_strdup_printf("%" G_GUINT64_FORMAT,network-5100);
        gtk_entry_set_text(GTK_ENTRY(goal_entry),value);
    }
    render_tip();show_saved();
}
static void lookup(void){
    if(busy || querying || !trusted())return;
    GSubprocess *p=g_subprocess_new(G_SUBPROCESS_FLAGS_STDOUT_PIPE,NULL,driver,"--gui",output,"tip","cpu","local","--scope=headers+kernels",NULL);
    if(!p)return;
    previous_target=network>5100?network-5100:0;
    network=0;querying=absolute=TRUE;refresh();
    gtk_widget_grab_focus(goal_entry);
    gtk_editable_select_region(GTK_EDITABLE(goal_entry),0,-1);
    g_subprocess_communicate_utf8_async(p,NULL,NULL,got_tip,NULL);
}
static void launch(gboolean check){
    if(busy){
        stopping=TRUE;show_saved();LABEL(status,T("Завершение…","Stopping…"));g_subprocess_send_signal(child,SIGTERM);return;
    }
    refresh();
    if(!trusted()){LABEL(status,T("Проверьте папку runtime","Check the runtime folder"));return;}
    plan_start=checkpoint=0;g_clear_pointer(&resume_file,g_free);
    auditing=check;
    if(check){LABEL(range,T("Проверка без сети","Offline verification"));LABEL(hint,"");LABEL(height,"—");}
    if(!check && by_height()){
        guint64 h=goal_value();
        if(!h || (!scratch() && !custom && h<=62)){
            LABEL(status,T("Нужна высота от 62 и выше исходной точки.","Enter a height of at least 62 above the starting point."));return;
        }
        if(h>256){
            GtkWidget *dlg=gtk_message_dialog_new(GTK_WINDOW(win),GTK_DIALOG_MODAL,GTK_MESSAGE_QUESTION,GTK_BUTTONS_YES_NO,
                T("Считать до высоты %s? Длинная история может занять месяцы. Каждые 64 блока сохраняется пара для продолжения.","Prove through height %s? A long history may take months. A resumable pair is saved every 64 blocks."),gtk_entry_get_text(GTK_ENTRY(goal_entry)));
            gtk_dialog_set_default_response(GTK_DIALOG(dlg),GTK_RESPONSE_NO);
            int answer=gtk_dialog_run(GTK_DIALOG(dlg));gtk_widget_destroy(dlg);
            if(answer!=GTK_RESPONSE_YES)return;
        }
    }
    gchar *n=check?g_strdup("check"):by_height()?g_strdup_printf("--height=%" G_GUINT64_FORMAT,goal_value()):g_strdup_printf("%d",count());
    child=g_subprocess_new(G_SUBPROCESS_FLAGS_STDOUT_PIPE,NULL,driver,"--gui",output,n,ACTIVE(device)==1?"cpu":"auto",
        !check && proof_mode()!=1 && gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(online))?"live":"local",
        proof_mode()==2?"--scope=headers+kernels":proof_mode()==1?"--scope=kernels":"--scope=headers",scratch()?"--genesis":custom,NULL);
    g_free(n);
    if(!child){LABEL(status,T("Не удалось запустить расчёт","Cannot start worker"));return;}
    busy=TRUE;successor=FALSE;show_saved();LABEL(status,T("Сверяем файлы…","Checking files…"));
    lines=g_data_input_stream_new(g_subprocess_get_stdout_pipe(child));
    g_data_input_stream_read_line_async(lines,G_PRIORITY_DEFAULT,NULL,receive,NULL);
}
static void run(void){launch(FALSE);}
static void audit_input(void){launch(TRUE);}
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
#include "node.h"
#ifndef QA
static gboolean login_start(gpointer unused){
    from_login=TRUE;
    start_node();
    from_login=FALSE;
    return G_SOURCE_REMOVE;
}
#endif
int main(int argc,char **argv){
    gchar *self=g_file_read_link("/proc/self/exe",NULL);if(!self)return 1;
    gchar *root=g_path_get_dirname(self);driver=g_build_filename(root,"runtime","point-driver",NULL);
    if(argc>1&&!strcmp(argv[1],"--json")){
        if(!trusted())return 1;
        argv[0]=driver;execv(driver,argv);return 1;
    }
    if(!gtk_init_check(&argc,&argv)){fputs("Use --json OUTPUT COUNT auto|cpu|cuda live|local [--genesis|POINT]\n",stderr);return 64;}
    signal(SIGPIPE,SIG_IGN);
    ru=g_str_has_prefix(setlocale(LC_MESSAGES,NULL),"ru");
    output=g_build_filename(g_get_user_data_dir(),"GSZKR","Points",NULL);
    app_path=self;
#ifdef QA
    login_path=g_build_filename(root,"autostart-test","GSZKR-Point-Maker.desktop",NULL);
    if(argc==2 && !strcmp(argv[1],"--test-login"))return login_test();
#else
    login_path=g_build_filename(g_get_user_config_dir(),"autostart","GSZKR-Point-Maker.desktop",NULL);
#endif
    login_mode=read_login();
    gboolean login_requested=argc>1&&!strcmp(argv[1],"--login-node");
    if(login_requested && (argc!=4 || login_mode<0 ||
        strcmp(argv[2],(login_mode&1)?"internet":"lan") || strcmp(argv[3],(login_mode&2)?"cpu":"auto")))return 2;
    if(argc==2)custom=g_canonicalize_filename(argv[1],NULL);
    GtkCssProvider *css=gtk_css_provider_new();
    gtk_css_provider_load_from_data(css,
    "window,dialog {background:#101417;} window * {font-family: Sans;color:#f3f6f7;font-size:14px;}"
    "textview text {background:#191f23;color:#f3f6f7;}"
    "entry {background:#101417;color:white;border:1px solid #44515b;border-radius:6px;}"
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
    gtk_window_set_title(GTK_WINDOW(win),"GSZKR   /   Point Maker 0.4.8   /   Grin Mainnet");
    gtk_window_set_default_size(GTK_WINDOW(win),740,-1);gtk_container_set_border_width(GTK_CONTAINER(win),24);
    GtkWidget *v=gtk_box_new(GTK_ORIENTATION_VERTICAL,14);gtk_container_add(GTK_CONTAINER(win),v);
    GtkWidget *row=box(v,TRUE,14,NULL,FALSE);brand=label(row,"GSZKR   /   Point Maker","brand",TRUE);
    public_node=add(row,gtk_check_button_new(),NULL,FALSE);share=button(row,NULL,G_CALLBACK(start_node));lang=button(row,NULL,G_CALLBACK(toggle));title=label(v,"","header",FALSE);
    login_check=add(v,gtk_check_button_new(),NULL,FALSE);
    gtk_widget_set_halign(login_check,GTK_ALIGN_END);
    g_signal_connect(login_check,"toggled",G_CALLBACK(on_login),NULL);
    inputs=box(v,FALSE,12,"card",FALSE);row=box(inputs,TRUE,10,NULL,FALSE);
    scope=add(row,gtk_combo_box_text_new(),NULL,TRUE);
    mode=add(row,gtk_combo_box_text_new(),NULL,TRUE);choose=button(row,NULL,G_CALLBACK(browse));
    base=label(inputs,"",NULL,FALSE);gtk_label_set_ellipsize(GTK_LABEL(base),PANGO_ELLIPSIZE_MIDDLE);
    row=box(inputs,TRUE,10,NULL,FALSE);caption=label(row,"","dim",TRUE);amount=add(row,gtk_combo_box_text_new(),NULL,TRUE);
    device=add(row,gtk_combo_box_text_new(),NULL,TRUE);
    height_panel=box(inputs,FALSE,6,NULL,FALSE);
    row=box(height_panel,TRUE,10,NULL,FALSE);
    height_btn=button(row,NULL,G_CALLBACK(lookup));
    goal_entry=add(row,gtk_entry_new(),NULL,FALSE);
    gtk_entry_set_width_chars(GTK_ENTRY(goal_entry),11);
    gtk_entry_set_max_length(GTK_ENTRY(goal_entry),18);
    gtk_entry_set_input_purpose(GTK_ENTRY(goal_entry),GTK_INPUT_PURPOSE_DIGITS);
    tip_text=label(row,"","lime",TRUE);
    reason=label(height_panel,"","dim",FALSE);
    gtk_label_set_line_wrap(GTK_LABEL(reason),TRUE);gtk_label_set_max_width_chars(GTK_LABEL(reason),74);
    g_signal_connect(goal_entry,"changed",G_CALLBACK(edit_goal),NULL);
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
    verify_button=button(row,NULL,G_CALLBACK(audit_input));
    more=button(row,NULL,G_CALLBACK(extend));folder=button(row,NULL,G_CALLBACK(open_folder));
    g_signal_connect(scope,"changed",G_CALLBACK(scope_changed),NULL);
    g_signal_connect(mode,"changed",G_CALLBACK(changed),NULL);g_signal_connect(amount,"changed",G_CALLBACK(select_amount),NULL);
    g_signal_connect(device,"changed",G_CALLBACK(refresh),NULL);g_signal_connect(online,"toggled",G_CALLBACK(refresh),NULL);
    g_signal_connect(win,"delete-event",G_CALLBACK(close_window),NULL);g_signal_connect(win,"destroy",G_CALLBACK(gtk_main_quit),NULL);
    render();gtk_widget_show_all(win);refresh();
#ifdef QA
    ru=TRUE;render();
    if(argc==2 && !strcmp(argv[1],"--paired")){
        SELECT(scope,2);lookup();
        while(querying)gtk_main_iteration();
        if(!network || goal_value()!=network-5100)return 1;
    }
    if(argc==3 && !strcmp(argv[1],"--events")){
        gchar *events=NULL;
        if(!g_file_get_contents(argv[2],&events,NULL,NULL))return 1;
        gchar **rows=g_strsplit(events,"\n",-1);
        for(int j=0;rows[j];j++)update_line(rows[j]);
        g_strfreev(rows);g_free(events);
        if(!gtk_widget_get_visible(traffic)||!successor||!saved)return 1;
        LABEL(status,"Точка создана и проверена в Mainnet");
        gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(progress),1);show_saved();
    }else if(proof_mode()!=2)SELECT(mode,1);
    while(gtk_events_pending())gtk_main_iteration();
    GdkPixbuf *img=gtk_offscreen_window_get_pixbuf(GTK_OFFSCREEN_WINDOW(win));
    if(!img||!gdk_pixbuf_save(img,argc==3?"linux-traffic.png":"linux-genesis.png","png",NULL,NULL))return 1;
    g_object_unref(img);return 0;
#else
    if(login_requested){
        gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(public_node),!!(login_mode&1));
        SELECT(device,!!(login_mode&2));
        g_idle_add(login_start,NULL);
    }
    gtk_main();return 0;
#endif
}
