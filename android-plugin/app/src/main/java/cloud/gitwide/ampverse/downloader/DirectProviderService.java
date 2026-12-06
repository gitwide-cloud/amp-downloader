package cloud.gitwide.ampverse.downloader;

import android.app.Service;
import android.content.Intent;
import android.os.*;
import org.json.*;
import java.util.concurrent.*;

/** JSON requests on Messenger IPC; owns its networking in a separate Android process. */
public final class DirectProviderService extends Service {
 private final ExecutorService worker=Executors.newSingleThreadExecutor();
 private volatile DirectAudio operation;
 private volatile String activeId="";
 private final Messenger inbound=new Messenger(new Handler(Looper.getMainLooper(),message->{
  Bundle data=message.getData();Messenger reply=message.replyTo;if(reply==null)return true;
  JSONObject request;try{String text=data.getString("json","");if(text.length()>65536)throw new IllegalArgumentException("Request too large");request=new JSONObject(text);}catch(Exception e){return true;}
  String id=request.optString("request_id"),verb=request.optString("verb");
  if(verb.equals("cancel")){if(id.equals(activeId)&&operation!=null)operation.cancel();return true;}
  ParcelFileDescriptor descriptor=data.getParcelable("out");
  if(operation!=null){try{if(descriptor!=null)descriptor.close();}catch(Exception ignored){}send(reply,id,false,"Provider is busy",null);return true;}
  DirectAudio next=new DirectAudio();operation=next;activeId=id;
  worker.execute(()->{
   JSONObject result=new JSONObject();boolean ok=true;String failure="";
   try{
    String url=request.optString("url");
    if(verb.equals("ping")){}
    else if(verb.equals("resolve")||verb.equals("inspect")){result.put("title",next.resolve(url));result.put("id",url);if(verb.equals("inspect"))result.put("kind","song").put("quality","Direct audio; source bitrate not supplied");}
    else if(verb.equals("fetch")){
     if(descriptor==null)throw new IllegalArgumentException("Missing download output");
     try(ParcelFileDescriptor.AutoCloseOutputStream out=new ParcelFileDescriptor.AutoCloseOutputStream(descriptor)){
      long[] last={0};long bytes=next.fetch(url,out,(current,total)->{long now=SystemClock.elapsedRealtime();if(now-last[0]>=100){last[0]=now;try{JSONObject event=new JSONObject().put("event","progress").put("bytes",current).put("total",total);send(reply,id,true,"",event);}catch(Exception ignored){}}});result.put("bytes",bytes);
     }
    }else throw new IllegalArgumentException("Unknown provider verb");
   }catch(Exception error){ok=false;failure=error.getMessage();}
   finally{try{if(descriptor!=null)descriptor.close();}catch(Exception ignored){}activeId="";operation=null;}
   send(reply,id,ok,failure,result);
  });return true;
 }));
 private static void send(Messenger target,String id,boolean ok,String error,JSONObject value){try{JSONObject result=value==null?new JSONObject():value;result.put("request_id",id).put("ok",ok);if(!ok)result.put("error",error);Message reply=Message.obtain();Bundle data=new Bundle();data.putString("json",result.toString());reply.setData(data);target.send(reply);}catch(Exception ignored){}}
 @Override public IBinder onBind(Intent intent){return inbound.getBinder();}
 @Override public void onDestroy(){if(operation!=null)operation.cancel();worker.shutdownNow();super.onDestroy();}
}
