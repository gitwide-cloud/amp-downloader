package cloud.gitwide.ampverse.downloader;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.os.*;
import android.provider.DocumentsContract;
import android.view.*;
import android.widget.*;
import com.arthenica.ffmpegkit.*;
import org.json.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;

/** Phone-local Lab plug-in screen. Providers run through Android IPC, not in this UI. */
public final class DownloadActivity extends Activity {
 static final String PROVIDERS="cloud.gitwide.ampverse.DOWNLOAD_PROVIDER";
 static final int SAVE=10,IMPORT=11,LOCAL=12,BATCH=13;
 PlaylistImporter playlistImporter;PlaylistPreview preview;java.util.ArrayDeque<JSONObject> batch;Uri batchFolder;String batchExtension,batchRate;ComponentName batchProvider;int batchFailed;
 final Handler main=new Handler(Looper.getMainLooper());
 final ExecutorService files=Executors.newSingleThreadExecutor();
 final ArrayList<Provider> providers=new ArrayList<>();
 ScrollView pageScroll;LinearLayout downloadPanel,importerPanel;
 EditText link;Spinner providerChoice,format,bitrate;TextView status;ProgressBar progress;
 Button download,cancel,open,library;Job current;Uri lastSaved,localSource;boolean closed;
 ZipCall checking;
 static final class Provider {String zip;String name;ComponentName component;Provider(String n,ComponentName c){name=n;component=c;} }
 final class Job {
  final String id=UUID.randomUUID().toString(),source,extension;final String rate;final Uri destination;
  ZipCall zipCall; final JSONObject binding;final File directory,raw,converted;Messenger remote;boolean bound;volatile boolean cancelled;long conversion=-1;String stage="resolve";
  final Messenger replies=new Messenger(new Handler(Looper.getMainLooper(),m->{reply(this,m);return true;}));
  final Runnable deadline=()->fail(this,"Download timed out");
  final ServiceConnection connection=new ServiceConnection(){
   public void onServiceConnected(ComponentName name,IBinder binder){if(current!=Job.this||cancelled)return;remote=new Messenger(binder);send(Job.this,"resolve",null);}
   public void onServiceDisconnected(ComponentName name){fail(Job.this,"Provider disconnected");}
   public void onNullBinding(ComponentName name){fail(Job.this,"Provider rejected the connection");}
   public void onBindingDied(ComponentName name){fail(Job.this,"Provider connection ended");}
  };
  Job(String url,String ext,Uri uri,String selectedRate){binding=playlistImporter==null?null:playlistImporter.binding(url);source=url;extension=ext;rate=selectedRate;destination=uri;directory=new File(getCacheDir(),"download-"+id);raw=new File(directory,"source.audio");converted=new File(directory,"result."+ext);}
 }
 TextView text(String value,int size){TextView v=new TextView(this);v.setText(value);v.setTextSize(size);v.setTextColor(0xffedf3f6);v.setPadding(8,10,8,6);return v;}
 Button button(String title,Runnable action){Button b=new Button(this);b.setText(title);b.setAllCaps(false);b.setMinHeight((int)(48*getResources().getDisplayMetrics().density));b.setOnClickListener(v->action.run());return b;}
 @Override public void onCreate(Bundle saved){super.onCreate(saved);
  ScrollView scroll=new ScrollView(this);LinearLayout body=new LinearLayout(this);body.setOrientation(LinearLayout.VERTICAL);body.setPadding(20,20,20,30);body.setBackgroundColor(0xff0b141a);scroll.addView(body);scroll.setFitsSystemWindows(true);setContentView(scroll);
  body.addView(text("ϟ AMP VERSE · Downloader",24));body.addView(text("Save audio on this phone, then open it in Lab. No server needed.",15));
  pageScroll=scroll;LinearLayout navigation=new LinearLayout(this);Button downloadsTab=button("Downloads",()->showDownloads());downloadsTab.setContentDescription("Open Downloads");Button importerTab=button("Playlist importer",()->showImporter("importer"));importerTab.setContentDescription("Open Playlist importer");Button wantedTab=button("To find",()->showImporter("wanted"));wantedTab.setContentDescription("Open To find");for(Button tab:new Button[]{downloadsTab,importerTab,wantedTab})navigation.addView(tab,new LinearLayout.LayoutParams(0,-2,1));body.addView(navigation);
  status=text("Ready. The included provider accepts direct audio-file links.",15);body.addView(status);
  LinearLayout workspace=new LinearLayout(this);workspace.setOrientation(LinearLayout.VERTICAL);body.addView(workspace);downloadPanel=new LinearLayout(this);downloadPanel.setOrientation(LinearLayout.VERTICAL);workspace.addView(downloadPanel);body=downloadPanel;
  body.addView(text("Audio link",16));link=new EditText(this);link.setSingleLine(true);link.setTextColor(0xffedf3f6);link.setHintTextColor(0xffa7bac5);link.setHint("Paste an audio link");link.setInputType(17);LinearLayout entry=new LinearLayout(this);entry.addView(link,new LinearLayout.LayoutParams(0,-2,1));entry.addView(button("×",()->{if(preview!=null)preview.clear();}));entry.addView(button("✓",()->{if(preview!=null)preview.inspect();}));body.addView(entry);
  body.addView(button("Paste",()->{ClipboardManager clipboard=(ClipboardManager)getSystemService(CLIPBOARD_SERVICE);if(clipboard.hasPrimaryClip()&&clipboard.getPrimaryClip().getItemCount()>0)link.setText(clipboard.getPrimaryClip().getItemAt(0).coerceToText(this));}));
  body.addView(button("Import provider ZIP\u2026",()->startActivityForResult(
      new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE),41)));
  body.addView(button("Check providers",this::checkProviders));
  body.addView(text("Provider",16));providerChoice=new Spinner(this);body.addView(providerChoice);body.addView(button("Add provider manifest",()->{Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("application/json").addCategory(Intent.CATEGORY_OPENABLE);startActivityForResult(i,IMPORT);}));
  body.addView(text("Save as",16));format=new Spinner(this);format.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_spinner_dropdown_item,new String[]{"MP3","M4A"}));body.addView(format);
  body.addView(text("Bitrate (kbps)",16));bitrate=new Spinner(this);bitrate.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_spinner_dropdown_item,new String[]{"128","192","256","320"}));bitrate.setSelection(1);body.addView(bitrate);
  body.addView(button("Choose local audio to convert",()->{if(current!=null)return;Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").putExtra(Intent.EXTRA_MIME_TYPES,new String[]{"audio/*","video/*"}).addCategory(Intent.CATEGORY_OPENABLE);startActivityForResult(i,LOCAL);}));
  body.addView(button("Use audio link instead",()->{if(current==null){localSource=null;status.setText("Paste an audio link, then Download / Convert.");}}));
  body.addView(text("Conversion keeps your original file. Higher bitrate does not improve source quality.",13));
  download=button("Download / Convert",()->chooseDestination());download.setBackgroundTintList(android.content.res.ColorStateList.valueOf(0xffffd600));download.setTextColor(0xff081015);body.addView(download);
  progress=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);progress.setMax(1000);body.addView(progress);
  cancel=button("Cancel",()->{batch=null;if(current!=null)fail(current,"Canceled. Existing music was kept.");});cancel.setEnabled(false);body.addView(cancel);
  open=button("Send to Lab",()->{if(lastSaved==null)return;Intent i=new Intent("cloud.gitwide.ampverse.OPEN_IN_LAB").setDataAndType(lastSaved,"audio/*").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);i.setClipData(ClipData.newRawUri("Downloaded audio",lastSaved));try{startActivity(Intent.createChooser(i,"Open in AMP Lab"));}catch(ActivityNotFoundException e){status.setText("Install the compatible AMP Lab update to open this audio. Your saved file is available in Files.");}});open.setEnabled(false);body.addView(open);
  library=button("Send to Library",()->handoff("cloud.gitwide.ampverse.ADD_TO_LIBRARY","Send to Library"));library.setEnabled(false);body.addView(library);
  LinearLayout previewPanel=new LinearLayout(this);previewPanel.setOrientation(LinearLayout.VERTICAL);body.addView(previewPanel);preview=new PlaylistPreview(this,previewPanel);link.addTextChangedListener(new android.text.TextWatcher(){public void beforeTextChanged(CharSequence s,int st,int count,int after){}public void onTextChanged(CharSequence s,int st,int before,int count){preview.changedSource();}public void afterTextChanged(android.text.Editable s){}});
  LinearLayout importPanel=new LinearLayout(this);importPanel.setOrientation(LinearLayout.VERTICAL);workspace.addView(importPanel);importerPanel=importPanel;importerPanel.setVisibility(View.GONE);playlistImporter=new PlaylistImporter(this,importPanel);
  body.addView(text("Only compatible providers can handle a source. Provider add-ons are installed separately; importing a manifest does not install executable code.",13));refreshProviders();
 }
 void showDownloads(){if(downloadPanel==null||importerPanel==null)return;downloadPanel.setVisibility(View.VISIBLE);importerPanel.setVisibility(View.GONE);pageScroll.post(()->pageScroll.smoothScrollTo(0,0));}
 void showImporter(String mode){if(playlistImporter==null)return;playlistImporter.mode=mode;playlistImporter.page=0;playlistImporter.render();downloadPanel.setVisibility(View.GONE);importerPanel.setVisibility(View.VISIBLE);pageScroll.post(()->pageScroll.smoothScrollTo(0,0));}
 void handoff(String action,String title){if(lastSaved==null)return;Intent intent=new Intent(action).setDataAndType(lastSaved,"audio/*").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);intent.setClipData(ClipData.newRawUri("Saved audio",lastSaved));if(intent.resolveActivity(getPackageManager())==null){status.setText("Install the compatible AMP Verse update first. Your saved audio stays in its current location.");return;}try{startActivity(Intent.createChooser(intent,title));}catch(ActivityNotFoundException e){status.setText("No compatible AMP Verse app is installed.");}}
 void importZip(Uri uri){
  if(current!=null||batch!=null){status.setText("Finish downloading first.");return;}
  status.setText("Checking ZIP\u2026");
  String key=UUID.randomUUID().toString();
  File folder=new File(getFilesDir(),key);
  files.execute(()->{
   try(InputStream input=getContentResolver().openInputStream(uri)){
    JSONObject info=ProviderArchive.extract(input,folder);
    String name=info.getString("name"),sites=info.getJSONArray("hosts").join(", ");
    main.post(()->{
     if(closed){ProviderArchive.remove(folder);return;}
     String pref="zip/"+name;
     SharedPreferences settings=getPreferences(0);
     String old=settings.getString(pref,null);
     new AlertDialog.Builder(this).setTitle((old==null?"Install ":"Replace ")+name+"?")
       .setMessage("Websites: "+sites+"\\n\\nOnly install code you trust. It runs with Downloader's permissions and can use the internet.")
       .setPositiveButton("Install",(dialog,which)->{
         String backup=settings.getString("backup/"+name,null);
         settings.edit().putString(pref,key).putString("backup/"+name,old).apply();
         if(backup!=null)files.execute(()->ProviderArchive.remove(new File(getFilesDir(),backup)));
         refreshProviders();
         for(int i=0;i<providers.size();i++)if(key.equals(providers.get(i).zip))providerChoice.setSelection(i);
         status.setText(name+" installed. Choose Check providers to try it.");
       }).setNegativeButton("Cancel",(dialog,which)->files.execute(()->ProviderArchive.remove(folder)))
       .setOnCancelListener(dialog->files.execute(()->ProviderArchive.remove(folder))).show();
    });
   }catch(Exception e){main.post(()->status.setText("Cannot install ZIP. "+e.getMessage()));}
  });
 }
 void checkProviders(){
  if(checking!=null)return;
  ArrayDeque<Provider> queue=new ArrayDeque<>();
  for(Provider p:providers)if(p.zip!=null)queue.add(p);
  if(queue.isEmpty()){status.setText("Import a provider ZIP first.");return;}
  checkNext(queue,"");
 }
 void checkNext(ArrayDeque<Provider> queue,String report){
  if(queue.isEmpty()){checking=null;status.setText(report);return;}
  Provider provider=queue.remove();
  status.setText("Checking "+provider.name+"\u2026");
  checking=new ZipCall(this);
  checking.start(provider.zip,"ping","",null,null,result->checkNext(queue,report+provider.name+
    (result.optBoolean("ok")?" ready":": "+result.optString("error","Check failed"))+"\\n"));
 }
 void refreshProviders(){
  providers.clear();HashSet<ComponentName> seen=new HashSet<>();
  for(ResolveInfo found:getPackageManager().queryIntentServices(new Intent(PROVIDERS),PackageManager.GET_META_DATA)){
   ServiceInfo service=found.serviceInfo;if(service==null||(!service.exported&&!service.packageName.equals(getPackageName()))||service.metaData==null||service.metaData.getInt("amp.provider.protocol")!=1)continue;
   ComponentName component=new ComponentName(service.packageName,service.name);if(seen.add(component))providers.add(new Provider(service.metaData.getString("amp.provider.name",service.name),component));
  }
  try{JSONArray saved=new JSONArray(getPreferences(0).getString("providers","[]"));for(int n=0;n<saved.length();n++){JSONObject item=saved.getJSONObject(n);ComponentName c=ComponentName.unflattenFromString(item.getString("component"));if(c!=null&&seen.add(c)){ServiceInfo service=getPackageManager().getServiceInfo(c,PackageManager.GET_META_DATA);if(service.exported)providers.add(new Provider(item.getString("name"),c));}}}catch(Exception ignored){}
  for(Map.Entry<String,?> e:getPreferences(0).getAll().entrySet()){
   if(!e.getKey().startsWith("zip/")) continue;
   String key=(String)e.getValue();
   Provider p=new Provider(e.getKey().substring(4)+" (ZIP)",new ComponentName(this,"zip."+key));
   p.zip=key;
   providers.add(p);
  }
  providers.sort((a,b)->a.name.compareToIgnoreCase(b.name));ArrayList<String> names=new ArrayList<>();for(Provider p:providers)names.add(p.name);providerChoice.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_spinner_dropdown_item,names));
 }
 void chooseDestination(){
  if(current!=null)return;if(localSource==null&&link.getText().toString().trim().isEmpty()){status.setText("Paste a link first.");return;}if(localSource==null&&providers.isEmpty()){status.setText("Install a compatible provider first.");return;}
  Intent save=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(format.getSelectedItemPosition()==0?"audio/mpeg":"audio/mp4").putExtra(Intent.EXTRA_TITLE,"AMP Audio."+(format.getSelectedItemPosition()==0?"mp3":"m4a"));startActivityForResult(save,SAVE);
 }
 @Override protected void onActivityResult(int request,int result,Intent data){super.onActivityResult(request,result,data);if(request>=PlaylistImporter.READ&&request<=PlaylistImporter.FILL){playlistImporter.result(request,result,data);return;}if(result!=RESULT_OK||data==null||data.getData()==null)return;
  if(request==41){importZip(data.getData());return;}
  if(request==BATCH){batchFolder=data.getData();try{getContentResolver().takePersistableUriPermission(batchFolder,Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_WRITE_URI_PERMISSION);}catch(SecurityException ignored){}nextSelected();return;}
  if(request==LOCAL){localSource=data.getData();try{getContentResolver().takePersistableUriPermission(localSource,Intent.FLAG_GRANT_READ_URI_PERMISSION);}catch(SecurityException ignored){}status.setText("Local audio selected. Choose bitrate, then Download / Convert.");return;}
  if(request==IMPORT){importProvider(data.getData());return;}
  if(request==SAVE){try{getContentResolver().takePersistableUriPermission(data.getData(),Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_WRITE_URI_PERMISSION);}catch(SecurityException ignored){}begin(data.getData());}
 }
 void importProvider(Uri uri){
  try(InputStream input=getContentResolver().openInputStream(uri)){
   ByteArrayOutputStream bytes=new ByteArrayOutputStream();byte[] buffer=new byte[4096];int n;while((n=input.read(buffer))!=-1){if(bytes.size()+n>65536)throw new IOException("Provider manifest is too large");bytes.write(buffer,0,n);}
   JSONObject item=new JSONObject(bytes.toString("UTF-8"));String name=item.getString("name");ComponentName c=ComponentName.unflattenFromString(item.getString("component"));if(c==null||name.isEmpty()||name.length()>128)throw new IOException("Invalid Android provider manifest");ServiceInfo service=getPackageManager().getServiceInfo(c,PackageManager.GET_META_DATA);if((!service.exported&&!service.packageName.equals(getPackageName()))||service.metaData==null||service.metaData.getInt("amp.provider.protocol")!=1)throw new IOException("Provider is not compatible with this app");
   new AlertDialog.Builder(this).setTitle("Add "+name+"?").setMessage("This installed provider will receive links you select and a temporary output for each download.").setPositiveButton("Add provider",(dialog,which)->{try{JSONArray list=new JSONArray(getPreferences(0).getString("providers","[]"));list.put(new JSONObject().put("name",name).put("component",c.flattenToString()));getPreferences(0).edit().putString("providers",list.toString()).apply();refreshProviders();status.setText("Provider added.");}catch(Exception e){status.setText(e.getMessage());}}).setNegativeButton("Cancel",null).show();
  }catch(Exception e){status.setText("Cannot add provider: "+e.getMessage()+". Android providers need an installed component; desktop executables do not run here.");}
 }
 void begin(Uri destination){begin(link.getText().toString().trim(),destination,format.getSelectedItemPosition()==0?"mp3":"m4a",bitrate.getSelectedItem().toString()+"k");}
 void begin(String source,Uri destination,String extension,String rate){
  Job job=new Job(source,extension,destination,rate);if(!job.directory.mkdir()){status.setText("Cannot prepare temporary storage");return;}
  current=job;download.setEnabled(false);providerChoice.setEnabled(false);format.setEnabled(false);bitrate.setEnabled(false);cancel.setEnabled(true);open.setEnabled(false);library.setEnabled(false);progress.setIndeterminate(true);status.setText("Inspecting link…");
  if(localSource!=null){Uri localUri=localSource;status.setText("Reading selected audio…");main.postDelayed(job.deadline,180000);files.execute(()->{try(InputStream input=getContentResolver().openInputStream(localUri);OutputStream output=new FileOutputStream(job.raw)){if(input==null)throw new IOException("Cannot open selected audio");byte[] buffer=new byte[65536];long total=0;int n;while((n=input.read(buffer))!=-1){if(job.cancelled)throw new IOException("Canceled");total+=n;if(total>512L*1024*1024)throw new IOException("Selected audio exceeds 512 MB");output.write(buffer,0,n);}if(total==0)throw new IOException("Selected file is empty");main.post(()->{if(current==job&&!job.cancelled)convert(job);});}catch(Exception e){main.post(()->fail(job,e.getMessage()));}});return;}
  int selected=providerChoice.getSelectedItemPosition();if(selected<0||selected>=providers.size()){fail(job,"Selected provider is no longer available");return;}Provider provider=providers.get(selected);
  if(provider.zip!=null){
   job.zipCall=new ZipCall(this);
   job.zipCall.start(provider.zip,"resolve",source,null,null,result->{
    if(current!=job)return;
    String id=result.optString("id");
    if(!result.optBoolean("ok")||id.isEmpty()){fail(job,result.optString("error","Song unavailable."));return;}
    status.setText("Downloading audio\u2026");
    job.zipCall=new ZipCall(this);
    job.zipCall.start(provider.zip,"fetch",source,id,job.raw,done->{
     if(current!=job)return;
     if(!done.optBoolean("ok")||job.raw.length()==0||job.raw.length()>1024L*1024*1024){
      fail(job,done.optString("error","No playable song was saved."));return;
     }
     convert(job);
    });
   });
   return;
  }
  try{job.bound=bindService(new Intent(PROVIDERS).setComponent(provider.component),job.connection,BIND_AUTO_CREATE);if(!job.bound)fail(job,"Cannot connect to provider");else main.postDelayed(job.deadline,180000);}catch(Exception e){fail(job,e.getMessage());}
 }
 void send(Job job,String verb,ParcelFileDescriptor output){
  try{JSONObject request=new JSONObject().put("request_id",job.id).put("verb",verb).put("url",job.source);Message message=Message.obtain();Bundle data=new Bundle();data.putString("json",request.toString());if(output!=null)data.putParcelable("out",output);message.setData(data);message.replyTo=job.replies;job.remote.send(message);}catch(Exception e){if(!verb.equals("cancel"))fail(job,"Provider communication failed: "+e.getMessage());}
 }
 void reply(Job job,Message message){
  if(current!=job||job.cancelled||closed)return;
  try{String text=message.getData().getString("json","");if(text.length()>1048576)throw new IOException("Provider reply too large");JSONObject result=new JSONObject(text);if(!job.id.equals(result.optString("request_id")))throw new IOException("Provider reply belongs to a different download");if(!result.optBoolean("ok"))throw new IOException(result.optString("error","Provider failed"));
   if(result.optString("event").equals("progress")){long bytes=result.optLong("bytes"),total=result.optLong("total",-1);progress.setIndeterminate(total<=0);if(total>0)progress.setProgress((int)Math.min(1000,bytes*1000/total));status.setText("Downloading · "+bytes/1048576+" MB"+(total>0?" of "+total/1048576+" MB":""));return;}
   if(job.stage.equals("resolve")){job.stage="fetch";status.setText("Downloading audio…");try(ParcelFileDescriptor output=ParcelFileDescriptor.open(job.raw,ParcelFileDescriptor.MODE_CREATE|ParcelFileDescriptor.MODE_TRUNCATE|ParcelFileDescriptor.MODE_WRITE_ONLY)){send(job,"fetch",output);}return;}
   if(job.stage.equals("fetch")){if(job.raw.length()==0)throw new IOException("Provider returned an empty file");convert(job);}
  }catch(Exception error){fail(job,error.getMessage());}
 }
 void convert(Job job){
  main.removeCallbacks(job.deadline);main.postDelayed(job.deadline,1800000);job.stage="convert";status.setText("Converting to "+job.extension.toUpperCase(Locale.ROOT)+"…");progress.setIndeterminate(true);
  String[] args={"-hide_banner","-nostdin","-n","-v","error","-protocol_whitelist","file,pipe","-i",job.raw.toString(),"-map","0:a:0","-vn","-c:a",job.extension.equals("mp3")?"libmp3lame":"aac","-ar","44100","-b:a",job.rate,"-f",job.extension.equals("mp3")?"mp3":"mp4",job.converted.toString()};
  FFmpegSession session=FFmpegKit.executeWithArgumentsAsync(args,finished->main.post(()->{if(current!=job||closed||job.cancelled)return;if(!ReturnCode.isSuccess(finished.getReturnCode())){fail(job,"Audio conversion failed");return;}files.execute(()->publish(job));}));job.conversion=session.getSessionId();
 }
 void publish(Job job){
  try{if(job.cancelled||job.converted.length()==0)throw new IOException("Conversion canceled or empty");try(InputStream input=new FileInputStream(job.converted);OutputStream output=getContentResolver().openOutputStream(job.destination,"wt")){if(output==null)throw new IOException("Cannot open save destination");byte[] bytes=new byte[65536];int n;while((n=input.read(bytes))!=-1){if(job.cancelled)throw new IOException("Canceled");output.write(bytes,0,n);}output.flush();}
   main.post(()->{if(current!=job)return;lastSaved=job.destination;release(job);status.setText("Saved on this phone. Open it in AMP Lab or find it in Files.");if(playlistImporter!=null)playlistImporter.completed(job.destination,job.binding);open.setEnabled(true);library.setEnabled(true);progress.setIndeterminate(false);progress.setProgress(1000);nextSelected();if(playlistImporter!=null)playlistImporter.deliver();});
  }catch(Exception e){main.post(()->fail(job,e.getMessage()));}
 }
 void fail(Job job,String message){if(current!=job)return;if(batch!=null&&!closed)batchFailed++;job.cancelled=true;if(job.remote!=null)send(job,"cancel",null);if(job.conversion>=0)FFmpegKit.cancel(job.conversion);release(job);files.execute(()->{try{DocumentsContract.deleteDocument(getContentResolver(),job.destination);}catch(Exception ignored){}});status.setText(message==null?"Download failed":message);progress.setIndeterminate(false);progress.setProgress(0);nextSelected();}
 void release(Job job){if(job.zipCall!=null)job.zipCall.cancel();main.removeCallbacks(job.deadline);if(job.bound){try{unbindService(job.connection);}catch(Exception ignored){}job.bound=false;}current=null;download.setEnabled(true);providerChoice.setEnabled(true);format.setEnabled(true);bitrate.setEnabled(true);cancel.setEnabled(false);files.execute(()->{job.raw.delete();job.converted.delete();job.directory.delete();});}
 void downloadSelection(List<JSONObject> selected){if(current!=null||selected.isEmpty())return;batch=new java.util.ArrayDeque<>(selected);batchFailed=0;batchProvider=providers.get(providerChoice.getSelectedItemPosition()).component;batchExtension=format.getSelectedItemPosition()==0?"mp3":"m4a";batchRate=bitrate.getSelectedItem().toString()+"k";localSource=null;startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_WRITE_URI_PERMISSION|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION),BATCH);}
 void nextSelected(){if(closed||current!=null||batch==null||batchFolder==null)return;if(batch.isEmpty()){batch=null;if(playlistImporter!=null)playlistImporter.deliver();status.setText(batchFailed==0?"Selected downloads finished. Saved audio is available in the chosen folder.":"Selected downloads finished with "+batchFailed+" failed song(s). Completed files remain in the chosen folder.");if(preview!=null)preview.render();return;}JSONObject next=batch.removeFirst();Uri folder=batchFolder;String ext=batchExtension,rate=batchRate;files.execute(()->{try{Uri directory=DocumentsContract.buildDocumentUriUsingTree(folder,DocumentsContract.getTreeDocumentId(folder));String name=next.optString("title","Audio").replace('/','_').replace('\\','_');if(name.length()>100)name=name.substring(0,100);Uri destination=DocumentsContract.createDocument(getContentResolver(),directory,ext.equals("mp3")?"audio/mpeg":"audio/mp4",name+"."+ext);if(destination==null)throw new IOException("Cannot create download destination");main.post(()->{if(!closed){if(playlistImporter!=null&&next.optJSONObject("_playlist_binding")!=null)playlistImporter.pending=next.optJSONObject("_playlist_binding");begin(next.optString("url"),destination,ext,rate);}});}catch(Exception e){main.post(()->{status.setText("Cannot save selected song: "+e.getMessage());batch=null;});}});}
 @Override public void onRequestPermissionsResult(int request,String[] permissions,int[] results){super.onRequestPermissionsResult(request,permissions,results);if(request==43&&preview!=null)preview.library.refresh(false);}
 @Override protected void onDestroy(){closed=true;if(checking!=null)checking.cancel();if(preview!=null)preview.close();if(playlistImporter!=null)playlistImporter.close();if(current!=null)fail(current,"Download closed");files.shutdown();super.onDestroy();}
}
