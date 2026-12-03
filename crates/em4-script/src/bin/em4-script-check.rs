//! Reads every script below the given folders and files and lists what it could not make sense of.
use std::{env,fs,path::{Path,PathBuf}};

fn collect(path:&Path,out:&mut Vec<PathBuf>){
 if path.is_dir(){
  let mut entries:Vec<PathBuf>=fs::read_dir(path).into_iter().flatten().flatten().map(|e|e.path()).collect();
  entries.sort();
  for entry in entries{collect(&entry,out);}
 } else if path.extension().is_some_and(|e|e.eq_ignore_ascii_case("script")||e.eq_ignore_ascii_case("pscript")){out.push(path.to_path_buf());}
}

fn main(){
 let mut files=Vec::new();
 for arg in env::args().skip(1){collect(Path::new(&arg),&mut files);}
 let (mut parsed,mut packed,mut failed,mut warnings)=(0,0,0,0);
 for file in &files {
  let Ok(bytes)=fs::read(file) else{println!("{}: unreadable",file.display());failed+=1;continue};
  match em4_script::source(&bytes).map(|text|em4_script::parse(&text)) {
   None=>packed+=1,
   Some(Ok(script))=>{
    parsed+=1;
    warnings+=script.warnings.len();
    for warning in &script.warnings{println!("{}: {warning}",file.display());}
   },
   Some(Err(error))=>{println!("{}: {error}",file.display());failed+=1;},
  }
 }
 println!("{parsed} read with {warnings} places passed over, {failed} failed, {packed} not text");
 if failed>0{std::process::exit(1);}
}
