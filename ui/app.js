"use strict";
const $ = id => document.getElementById(id);
const key = location.hash.slice(1) || sessionStorage.getItem("session");
if (location.hash) { sessionStorage.setItem("session", key); history.replaceState(null, "", "/"); }
const status = message => { $("status").textContent = message; };
async function api(action, body={}) {
  const response=await fetch("/api/"+action,{method:"POST",headers:{"Content-Type":"application/json","X-Verso-Key":key||""},body:JSON.stringify(body)});
  if(response.status===403) throw Error("This workspace session is unavailable. Reopen Verso Browser.");
  const data=await response.json(); if(!response.ok) throw Error(data.error||"Request failed"); return data;
}
function address(raw) {
  const u=new URL(raw.includes("://")?raw:"https://"+raw);
  if(!["https:","http:"].includes(u.protocol)||u.username||u.password)throw Error("Enter an HTTP or HTTPS address without credentials.");
  return u.href;
}
function link(url,label){const a=document.createElement("a");a.href=address(url);a.textContent=label;a.target="_blank";a.rel="noopener noreferrer";return a;}
function show(title,text,sources=[]){$("result-title").textContent=title;$("answer").textContent=text;$("sources").replaceChildren(...sources.map(u=>link(u,u)));$("result").hidden=false;}
function run(fn){return async()=>{try{await fn()}catch(e){status(e.message)}};}
function button(label,fn){const b=document.createElement("button");b.textContent=label;b.onclick=run(fn);return b;}
async function library(){
 const rows=await api("library");const list=$("library");list.replaceChildren();
 if(!rows.length){list.textContent="Saved websites appear here.";return;}
 for(const e of rows){const li=document.createElement("li");li.append(link(e.url,e.title));
 if(e.offline)li.append(button("Read offline",async()=>show(e.title,await api("offline",{url:e.url}))));
 li.append(button("Remove",async()=>{await api("remove",{url:e.url});await library();status("Removed from library.");}));list.append(li);}
}
$("open").onclick=run(()=>{const a=link(address($("url").value),"");document.body.append(a);a.click();a.remove();});
$("url").onkeydown=e=>{if(e.key==="Enter")$("open").click();};
for(const action of ["bookmark","save"])$(action).onclick=run(async()=>{status("Saving…");await api(action,{url:address($("url").value)});await library();status(action==="save"?"Offline text saved.":"Bookmark saved.");});
$("ask").onclick=run(async()=>{status("Reading website…");const r=await api("ask",{url:address($("url").value),goal:$("goal").value,provider:$("provider").value,model:$("model").value});show("Answer",r.answer,r.sources);status("Reading complete.");});
$("voice").onclick=run(async()=>{status("Listening for a question…");$("goal").value=await api("voice");status("Review the question, then choose Read and answer.");});
run(library)();

