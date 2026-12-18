package cloud.gitwide.ampverse.downloader;
import android.app.Instrumentation;
import android.content.*;
import android.os.*;
import java.io.*;
import java.util.UUID;
import java.util.concurrent.*;
import org.json.*;

public class ProviderProbe extends Instrumentation {
 Bundle args;
 @Override public void onCreate(Bundle input){args=input;start();}
 @Override public void onStart(){
  Context context=getTargetContext();
  Bundle result=new Bundle();
  String key=UUID.randomUUID().toString();
  File dir=new File(context.getFilesDir(),key);
  File scratch=new File(context.getCacheDir(),"probe-audio");
  try {
   scratch.delete();
   try(InputStream in=new FileInputStream(new File(context.getFilesDir(),"provider.zip"))){
    ProviderArchive.extract(in,dir);
   }
   JSONObject ping=call(ZipWorker.Check.class,key,new JSONObject().put("verb","ping"),scratch);
   if(!ping.optBoolean("ok")) throw new IOException("Ping failed");
   result.putString("ping","passed");
   String url=args.getString("link","");
   if(!url.isEmpty()){
    JSONObject preview=call(ZipWorker.Inspect.class,key,new JSONObject().put("verb","inspect").put("url",url),scratch);
    if(!preview.optBoolean("ok")||scratch.exists())throw new IOException("Inspect failed");
    result.putString("preview","passed");
    JSONObject song=call(ZipWorker.class,key,new JSONObject().put("verb","resolve").put("url",url),scratch);
    if(!song.optBoolean("ok"))throw new IOException("Resolve failed");
    JSONObject save=call(ZipWorker.Fetch.class,key,new JSONObject().put("verb","fetch").put("url",url).put("id",song.getString("id")),scratch);
    if(!save.optBoolean("ok")||!scratch.isFile()||scratch.length()<40)throw new IOException("Fetch failed");
    result.putLong("bytes",scratch.length());
   }
   result.putString("result","PASS");
  }catch(Exception e){result.putString("error",e.toString());}
  finally{ProviderArchive.remove(dir);}
  finish(0,result);
 }
 JSONObject call(Class<?> type,String key,JSONObject request,File scratch) throws Exception{
  Context context=getTargetContext();
  BlockingQueue<String> replies=new ArrayBlockingQueue<>(1);
  ServiceConnection conn=new ServiceConnection(){
   public void onServiceConnected(ComponentName n,IBinder b){
    try{
     Message m=Message.obtain();
     m.getData().putString("key",key);
     m.getData().putString("request",request.toString());
     m.getData().putString("output",scratch.getAbsolutePath());
     m.replyTo=new Messenger(new Handler(Looper.getMainLooper(),(v)->{replies.offer(v.getData().getString("json",""));return true;}));
     new Messenger(b).send(m);
    }catch(Exception e){replies.offer("{}");}
   }
   public void onServiceDisconnected(ComponentName n){replies.offer("{}");}
  };
  if(!context.bindService(new Intent(context,type),conn,Context.BIND_AUTO_CREATE))throw new IOException("No service");
  try{
   String data=replies.poll(120,TimeUnit.SECONDS);
   if(data==null)throw new IOException("Timeout");
   return new JSONObject(data);
  }finally{context.unbindService(conn);}
 }
}
