use super::{hash,nodes,root,u64_at,fast,State};
pub struct Tree{pub n:u64,pub p:Vec<fast::Words>}
impl Tree {
 pub fn check(&self,s:&State){
  assert_eq!(self.p.len(),self.n.count_ones() as usize);
  assert_eq!(nodes(self.n),u64_at(&s.tip.wire,218),"kernel size");
  assert_eq!(root(self.n,&self.p),s.tip.wire[146..178],"kernel root");
 }
 pub fn summary(&self,s:&State)->[u8;224]{
  self.check(s);
  let mut v=[0;224];
  v[..112].copy_from_slice(&s.summary());
  v[112..144].copy_from_slice(&hash(&[&s.tip.wire]));
  v[144..152].copy_from_slice(&self.n.to_be_bytes());
  v[152..160].copy_from_slice(&nodes(self.n).to_be_bytes());
  v[160..192].copy_from_slice(&s.tip.wire[146..178]);
  v[192..].copy_from_slice(&hash(&[b"GRIN kernel checkpoint v1",&self.p.iter().copied().map(fast::encode).collect::<Vec<_>>().concat()]));
  v
 }
 pub fn add(&mut self,s:&State,input:&mut &[u8],end:u64){
  let h=s.tip.height();
  assert_eq!(nodes(end),u64_at(&s.tip.wire,218));
  let count=end.checked_sub(self.n).unwrap();
  assert!((1..=13326).contains(&count),"growth");
  let mut prev=None;let mut cb=false;
  for _ in 0..count{
   let (k,rest)=input.split_at(114);*input=rest;
   match k[0]{
    0=>assert_eq!(u64_at(k,9),0,"padding"),
    1=>{assert_eq!(k[1..17],[0;16],"coinbase padding");cb=true},
    2=>assert!(u64_at(k,9)<=h,"lock height"),
    3=>panic!("NRD disabled"),
    _=>panic!("features")
   }
   assert!(matches!(k[17],8|9),"excess prefix");
   if count>1{
    let id=hash(&[k]);
    if let Some(last)=prev{assert!(last<id,"kernel order")}
    prev=Some(id)
   }
   let mut pos=nodes(self.n);
   let mut x=fast::decode(&hash(&[&pos.to_be_bytes(),k]));
   for _ in 0..self.n.trailing_ones(){
    pos=pos.checked_add(1).unwrap();
    x=fast::parent(pos,&self.p.pop().unwrap(),&x);
   }
   self.p.push(x);self.n=self.n.checked_add(1).unwrap();
   assert_eq!(pos+1,nodes(self.n));
  }
  assert!(cb,"missing coinbase");
 }
}
