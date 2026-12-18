package cloud.gitwide.ampverse.downloader;
import android.content.*;
import android.os.*;
import android.widget.*;
import org.json.*;
import java.util.*;
/** Provider inspection plus local name-only ownership, independent of downloads. */
final class PlaylistPreview implements AutoCloseable {
 final DownloadActivity app;final LinearLayout panel;final LibraryNamesClient library;NameMatcher index;
 final List<Row> rows=new ArrayList<>();String filter="all",id="",source="";int page;Messenger remote;ComponentName inspectedProvider;boolean bound,closed;
 static final class Row {final JSONObject data;boolean selected,manual,expanded;NameMatcher.Found found;Row(JSONObject d){data=d;}}
 final Runnable timeout=()->finishError("Playlist inspection timed out");
 final Messenger replies;final ServiceConnection connection;
 PlaylistPreview(DownloadActivity a,LinearLayout p){app=a;panel=p;library=new LibraryNamesClient(a,value->{index=value;render();});
  replies=new Messenger(new Handler(Looper.getMainLooper(),message->{
   try{String text=message.getData().getString("json","");if(text.length()>750000)throw new IllegalStateException("Playlist details are too large");JSONObject result=new JSONObject(text);if(!id.equals(result.optString("request_id")))return true;if(!result.optBoolean("ok"))throw new IllegalStateException(result.optString("error","Inspection failed"));if(!source.equals(app.link.getText().toString().trim())){release();return true;}
    JSONArray items=result.optJSONArray("items");if(items==null&&"song".equals(result.optString("kind"))){items=new JSONArray().put(new JSONObject().put("title",result.optString("title")).put("artist",result.optString("artist")).put("url",source));}if(items==null||items.length()>1000)throw new IllegalStateException("Provider must return song or playlist items");rows.clear();for(int n=0;n<items.length();n++){JSONObject item=items.getJSONObject(n);if(item.optBoolean("available",true)){String url=item.optString("url");android.net.Uri uri=android.net.Uri.parse(url);if(url.length()>2048||!("https".equals(uri.getScheme())||"http".equals(uri.getScheme()))||uri.getHost()==null)throw new IllegalArgumentException("Provider returned an invalid song link");}rows.add(new Row(item));}release();render();app.status.setText("Choose songs, then Download selected. No audio downloaded during inspection.");
   }catch(Exception error){finishError(error.getMessage());}return true;
  }));
  connection=new ServiceConnection(){public void onServiceConnected(ComponentName n,IBinder b){remote=new Messenger(b);try{JSONObject body=new JSONObject().put("verb","inspect").put("url",source).put("request_id",id);Message m=Message.obtain();Bundle data=new Bundle();data.putString("json",body.toString());m.setData(data);m.replyTo=replies;remote.send(m);}catch(Exception e){finishError(e.getMessage());}}public void onServiceDisconnected(ComponentName n){finishError("Provider disconnected");}public void onNullBinding(ComponentName n){finishError("Provider rejected inspection");}public void onBindingDied(ComponentName n){finishError("Provider connection ended");}};
  render();library.refresh(false);
 }
 ZipCall zipCall;
 void inspect(){if(app.current!=null){app.status.setText("Wait for the current download to finish.");return;}release();source=app.link.getText().toString().trim();rows.clear();render();if(source.isEmpty()){app.status.setText("Paste a link first.");return;}int choice=app.providerChoice.getSelectedItemPosition();if(choice<0||choice>=app.providers.size()){app.status.setText("Choose an installed provider.");return;}id=UUID.randomUUID().toString();inspectedProvider=app.providers.get(choice).component;library.refresh(true);app.status.setText("Inspecting playlist; no audio is being downloaded…");app.main.postDelayed(timeout,120000);DownloadActivity.Provider selected=app.providers.get(choice);
  if(selected.zip!=null){
   String token=id;
   zipCall=new ZipCall(app);
   zipCall.start(selected.zip,"inspect",source,null,null,result->{
    try{
     Message m=Message.obtain();
     m.getData().putString("json",result.put("request_id",token).toString());
     replies.send(m);
    }catch(Exception e){finishError("Cannot read this playlist.");}
   });
   return;
  }
  try{bound=app.bindService(new Intent(DownloadActivity.PROVIDERS).setComponent(app.providers.get(choice).component),connection,Context.BIND_AUTO_CREATE);if(!bound)finishError("Cannot connect to the selected provider");}catch(Exception e){finishError(e.getMessage());}}
 NameMatcher.Name name(Row row){return new NameMatcher.Name(row.data.optString("artist"),row.data.optString("title"),row.data.optString("version"),"");}
 void render(){if(closed)return;panel.removeAllViews();if(rows.isEmpty()){panel.addView(app.text("Inspect a song or playlist to see what you already own.",15));return;}
  int have=0,maybe=0,missing=0;
  for(Row row:rows){row.found=index==null?null:index.find(name(row));if(row.found!=null){switch(row.found.status){case "have":have++;break;case "maybe":maybe++;break;default:missing++;}if(!row.manual)row.selected=row.found.status.equals("missing")&&row.data.optBoolean("available",true);}}
  panel.addView(app.text(index==null?"Library check unavailable":have+" have · "+maybe+" might have · "+missing+" missing",16));
  if(index!=null){LinearLayout filters=new LinearLayout(app);for(String[] f:new String[][]{{"all","All"},{"missing","Missing"},{"maybe","Might have"},{"have","Have"}})filters.addView(app.button(f[1],()->{filter=f[0];page=0;render();}),new LinearLayout.LayoutParams(0,-2,1));panel.addView(filters);panel.addView(app.button("Select missing only",()->{for(Row row:rows){row.selected=row.found!=null&&row.found.status.equals("missing")&&row.data.optBoolean("available",true);row.manual=true;}render();}));panel.addView(app.button("Copy missing list",()->{List<String> names=new ArrayList<>();for(Row row:rows)if(row.found!=null&&row.found.status.equals("missing"))names.add(NameMatcher.display(name(row)));((ClipboardManager)app.getSystemService(Context.CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Missing songs",String.join("\n",names)));}));}
  Button start=app.button("Download selected",()->{int choice=app.providerChoice.getSelectedItemPosition();if(!source.equals(app.link.getText().toString().trim())||choice<0||choice>=app.providers.size()||!app.providers.get(choice).component.equals(inspectedProvider)){app.status.setText("The source changed. Inspect the current link first.");return;}List<JSONObject> selected=new ArrayList<>();for(Row row:rows)if(row.selected&&row.data.optBoolean("available",true))selected.add(row.data);app.downloadSelection(selected);});start.setEnabled(rows.stream().anyMatch(r->r.selected)&&app.current==null);panel.addView(start);
  List<Row> visible=new ArrayList<>();for(Row row:rows)if(index==null||filter.equals("all")||filter.equals(row.found.status))visible.add(row);
  page=Math.min(page,Math.max(0,(visible.size()-1)/50));
  if(visible.size()>50){LinearLayout pages=new LinearLayout(app);Button previous=app.button("Previous",()->{page--;render();});previous.setEnabled(page>0);pages.addView(previous);pages.addView(app.text((page+1)+" / "+((visible.size()+49)/50),14));Button next=app.button("Next",()->{page++;render();});next.setEnabled((page+1)*50<visible.size());pages.addView(next);panel.addView(pages);}
  for(Row row:visible.subList(page*50,Math.min(visible.size(),(page+1)*50))){String badge=row.found==null?"":row.found.status.equals("have")?"Have it · ":row.found.status.equals("maybe")?"Might have · ":"Don't have · ";CheckBox check=new CheckBox(app);check.setText(badge+row.data.optString("artist")+" - "+row.data.optString("title"));check.setTextColor(row.found==null?0xffedf3f6:row.found.status.equals("have")?0xff55dc76:row.found.status.equals("maybe")?0xffffd600:0xffff6868);check.setMinHeight((int)(48*app.getResources().getDisplayMetrics().density));check.setChecked(row.selected);check.setEnabled(row.data.optBoolean("available",true));check.setOnCheckedChangeListener((b,selected)->{row.selected=selected;row.manual=true;start.setEnabled(rows.stream().anyMatch(r->r.selected)&&app.current==null);});panel.addView(check);
   if(row.found!=null&&!row.found.matches.isEmpty()){panel.addView(app.button(row.expanded?"Hide Library match":"Show Library match",()->{row.expanded=!row.expanded;render();}));if(row.expanded)for(NameMatcher.Name match:row.found.matches)panel.addView(app.text(match.artist+" - "+match.title+(match.version.isEmpty()?"":" ("+match.version+")")+"\n"+match.filename,14));}
  }
 }
 void changedSource(){if(!source.isEmpty()&&!source.equals(app.link.getText().toString().trim())){release();rows.clear();render();}}
 void clear(){release();rows.clear();source="";app.link.setText("");render();}
 void finishError(String message){release();app.status.setText(message==null?"Cannot inspect source":message);}
 void release(){if(zipCall!=null)zipCall.cancel();app.main.removeCallbacks(timeout);if(bound){try{app.unbindService(connection);}catch(Exception ignored){}bound=false;}remote=null;}
 public void close(){closed=true;release();library.close();}
}
