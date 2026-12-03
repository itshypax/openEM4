//! Reads every script below the given folders and files and lists what it could not make sense of.
//! With `--run` each script is also loaded into a game that offers nothing, which lists what
//! scripts ask the game for, the most wanted first.
use std::{collections::HashMap,env,fs,path::{Path,PathBuf}};
use em4_script::interp::{Host,Interp,Value};

struct Nothing;
impl Host for Nothing {
 fn call(&mut self,_:Option<&Value>,_:&str,_:&[Value])->Option<Value>{None}
 fn constant(&self,_:&str)->Option<Value>{None}
 fn construct(&mut self,_:&str,_:&[Value])->Option<Value>{None}
}

fn collect(path:&Path,out:&mut Vec<PathBuf>){
 if path.is_dir(){
  let mut entries:Vec<PathBuf>=fs::read_dir(path).into_iter().flatten().flatten().map(|e|e.path()).collect();
  entries.sort();
  for entry in entries{collect(&entry,out);}
 } else if path.extension().is_some_and(|e|e.eq_ignore_ascii_case("script")||e.eq_ignore_ascii_case("pscript")){out.push(path.to_path_buf());}
}

fn main(){
 let mut files=Vec::new();
 let run=env::args().any(|a|a=="--run");
 for arg in env::args().skip(1).filter(|a|a!="--run"){collect(Path::new(&arg),&mut files);}
 let (mut parsed,mut packed,mut failed,mut warnings)=(0,0,0,0);
 let (mut wanted,mut errors,mut objects)=(HashMap::<String,usize>::new(),0,0);
 for file in &files {
  let Ok(bytes)=fs::read(file) else{println!("{}: unreadable",file.display());failed+=1;continue};
  match em4_script::source(&bytes).map(|text|em4_script::parse(&text)) {
   None=>packed+=1,
   Some(Ok(script))=>{
    parsed+=1;
    warnings+=script.warnings.len();
    for warning in &script.warnings{println!("{}: {warning}",file.display());}
    if run {
     let mut interp=Interp::new(Nothing);
     interp.load(&script);
     for error in &interp.errors{println!("{}: {error}",file.display());}
     errors+=interp.errors.len();
     objects+=interp.instances.len();
     for name in interp.unknown{*wanted.entry(name).or_default()+=1;}
    }
   },
   Some(Err(error))=>{println!("{}: {error}",file.display());failed+=1;},
  }
 }
 if run {
  let mut wanted:Vec<(String,usize)>=wanted.into_iter().collect();
  wanted.sort_by(|a,b|b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
  for (name,files) in &wanted{println!("{files:5} {name}");}
  println!("{objects} objects created, {errors} errors while loading, {} names the game is asked for",wanted.len());
 }
 println!("{parsed} read with {warnings} places passed over, {failed} failed, {packed} not text");
 if failed>0{std::process::exit(1);}
}
