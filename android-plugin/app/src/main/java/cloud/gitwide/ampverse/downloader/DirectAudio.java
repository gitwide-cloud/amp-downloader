package cloud.gitwide.ampverse.downloader;

import java.io.*;
import java.net.*;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;

/** External direct-file provider; engine and GUI do not perform networking. */
public final class DirectAudio {
 public interface Progress { void bytes(long current,long total); }
 private final AtomicBoolean cancelled=new AtomicBoolean();
 private volatile HttpURLConnection active;
 public void cancel(){cancelled.set(true);HttpURLConnection c=active;if(c!=null)c.disconnect();}
 private HttpURLConnection open(String source)throws IOException{
  URL url=new URL(source);
  for(int redirects=0;redirects<6;redirects++){
   if(cancelled.get())throw new IOException("Canceled");
   if(!url.getProtocol().equals("https")&&!url.getProtocol().equals("http"))throw new IOException("Expected an HTTP audio link");
   String path=url.getPath().toLowerCase(Locale.ROOT);
   if(!path.matches(".*\\.(mp3|m4a|wav|flac|ogg|opus|aac|webm|aif|aiff)$"))throw new IOException("Not a direct audio URL; choose a matching provider");
   HttpURLConnection c=(HttpURLConnection)url.openConnection();active=c;c.setConnectTimeout(10000);c.setReadTimeout(15000);c.setInstanceFollowRedirects(false);c.setRequestProperty("Accept-Encoding","identity");c.setRequestProperty("User-Agent","AMP-Direct-Audio/1.0");
   int status=c.getResponseCode();
   if(status>=300&&status<=399){String location=c.getHeaderField("Location");c.disconnect();if(location==null)throw new IOException("Redirect has no destination");URL next=new URL(url,location);if(url.getProtocol().equals("https")&&!next.getProtocol().equals("https"))throw new IOException("Refusing an insecure redirect");url=next;continue;}
   if(status!=200){c.disconnect();throw new IOException("Audio server returned HTTP "+status);}
   String type=c.getContentType();type=type==null?"":type.split(";")[0].trim().toLowerCase(Locale.ROOT);
   if(!type.startsWith("audio/")&&!type.equals("application/ogg")){c.disconnect();throw new IOException("Link returned a page or unsupported content type");}
   return c;
  }
  throw new IOException("Too many redirects");
 }
 public String resolve(String url)throws IOException{
  HttpURLConnection c=open(url);try{String path=new URL(c.getURL().toString()).getPath();String name=path.substring(path.lastIndexOf('/')+1);return name.isEmpty()?"Audio":name;}finally{c.disconnect();active=null;}
 }
 public long fetch(String url,OutputStream output,Progress progress)throws IOException{
  HttpURLConnection c=open(url);try(InputStream in=c.getInputStream()){
   long total=c.getContentLengthLong(),bytes=0;if(total>536870912L)throw new IOException("Audio file exceeds 512 MB");byte[] buffer=new byte[65536];int n;
   while((n=in.read(buffer))!=-1){if(cancelled.get())throw new IOException("Canceled");bytes+=n;if(bytes>536870912L)throw new IOException("Audio file exceeds 512 MB");output.write(buffer,0,n);progress.bytes(bytes,total);}
   output.flush();if(bytes==0||total>=0&&total!=bytes)throw new IOException("Incomplete or empty audio download");return bytes;
  }finally{c.disconnect();active=null;}
 }
}
