// FSEvents only wakes reconciliation. Never use event paths as read authority.
use std::{ffi::{c_void,CString},ptr,path::Path};
type Ref=*const c_void;
type Callback=extern "C" fn(Ref,Ref,usize,Ref,Ref,Ref);
#[link(name="CoreServices",kind="framework")]
extern "C" {
 fn FSEventStreamCreate(allocator:Ref,callback:Callback,context:Ref,paths:Ref,since:u64,latency:f64,flags:u32)->Ref;
 fn FSEventStreamSetDispatchQueue(stream:Ref,queue:Ref);
 fn FSEventStreamStart(stream:Ref)->u8;
 fn FSEventStreamStop(stream:Ref);
 fn FSEventStreamInvalidate(stream:Ref);
 fn FSEventStreamRelease(stream:Ref);
 fn dispatch_get_global_queue(priority:isize,flags:usize)->Ref;
}
#[link(name="CoreFoundation",kind="framework")]
extern "C" {
 fn CFStringCreateWithCString(allocator:Ref,s:*const std::ffi::c_char,encoding:u32)->Ref;
 fn CFArrayCreate(allocator:Ref,values:*const Ref,count:isize,callbacks:Ref)->Ref;
 fn CFRelease(value:Ref);
}
extern "C" fn changed(_:Ref,_:Ref,_:usize,_:Ref,_:Ref,_:Ref){super::wake()}
pub struct Watch {stream:Ref,path:Ref}
impl Watch{
 pub fn start(root:&Path)->Option<Self>{
  let name=CString::new(root.to_str()?).ok()?;
  // The CFArray borrows the string, so hold it until the stream is invalidated.
  unsafe{
   let null=ptr::null();
   let path=CFStringCreateWithCString(null,name.as_ptr(),0x08000100);
   if path.is_null(){return None}
   let list=CFArrayCreate(null,&path,1,null);
   if list.is_null(){CFRelease(path);return None}
   let stream=FSEventStreamCreate(null,changed,null,list,u64::MAX,0.65,4);
   CFRelease(list);
   if stream.is_null(){CFRelease(path);return None}
   FSEventStreamSetDispatchQueue(stream,dispatch_get_global_queue(0,0));
   if FSEventStreamStart(stream)==0{
    FSEventStreamInvalidate(stream);FSEventStreamRelease(stream);CFRelease(path);
    return None
   }
   Some(Self{stream,path})
  }
 }
}
impl Drop for Watch{
 fn drop(&mut self){
  unsafe{FSEventStreamStop(self.stream);FSEventStreamInvalidate(self.stream);FSEventStreamRelease(self.stream);CFRelease(self.path)}
 }
}
