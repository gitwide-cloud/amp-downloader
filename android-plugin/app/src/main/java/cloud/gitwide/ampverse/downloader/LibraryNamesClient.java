package cloud.gitwide.ampverse.downloader;
import android.Manifest;
import android.content.*;
import android.content.pm.PackageManager;
import android.database.*;
import android.net.Uri;
import android.os.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
/** Read-only, permission-scoped name snapshot with change notifications; no polling. */
final class LibraryNamesClient implements AutoCloseable {
 static final String PERMISSION="cloud.gitwide.ampverse.permission.LIBRARY_NAMES";
 static final Uri URI=Uri.parse("content://cloud.gitwide.ampverse.library.names/names");
 final DownloadActivity app;final Consumer<NameMatcher> changed;final ExecutorService worker=Executors.newSingleThreadExecutor();
 final ContentObserver observer;boolean registered,asked,closed;int generation;
 LibraryNamesClient(DownloadActivity a,Consumer<NameMatcher> c){app=a;changed=c;observer=new ContentObserver(a.main){public void onChange(boolean self){refresh(false);}};}
 void refresh(boolean request){
  if(closed)return;
  if(app.getPackageManager().resolveContentProvider(URI.getAuthority(),0)==null){changed.accept(null);return;}
  if(app.checkSelfPermission(PERMISSION)!=PackageManager.PERMISSION_GRANTED){changed.accept(null);if(request&&!asked){asked=true;app.requestPermissions(new String[]{PERMISSION},43);}return;}
  if(!registered){app.getContentResolver().registerContentObserver(URI,true,observer);registered=true;}
  final int current=++generation;
  worker.execute(()->{
   NameMatcher index=null;
   try {List<NameMatcher.Name> names=new ArrayList<>();int offset=0,total=Integer.MAX_VALUE;String revision=null;
    while(offset<total){try(Cursor cursor=app.getContentResolver().query(URI.buildUpon().appendQueryParameter("offset",Integer.toString(offset)).build(),null,null,null,null)){
     if(cursor==null)throw new IllegalStateException("Library snapshot unavailable");int count=0;
     while(cursor.moveToNext()){String next=cursor.getString(4);if(revision!=null&&!revision.equals(next))throw new IllegalStateException("Library changed while reading names");revision=next;total=cursor.getInt(5);if(total>200000)throw new IllegalStateException("Library names exceed supported size");names.add(new NameMatcher.Name(cursor.getString(0),cursor.getString(1),cursor.getString(2),cursor.getString(3)));count++;}
     if(count==0)break;offset+=count;
    }}index=new NameMatcher(names);
   }catch(Exception ignored){/* Unavailable is displayed explicitly, never counted as missing. */}
   NameMatcher result=index;app.main.post(()->{if(!closed&&generation==current)changed.accept(result);});
  });
 }
 public void close(){closed=true;generation++;if(registered)app.getContentResolver().unregisterContentObserver(observer);worker.shutdownNow();}
}
