// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(chat-post.js);要改請改 r40b 原稿或搬法，不要手改這個檔
/* 席位碼:這一版產品只在同名時才顯示,這裡每一席都放 */
(function(){
const put=()=>{for(const w of document.querySelectorAll('.pp .ppw')){if(w.querySelector('.cd5'))continue;const i=w.querySelector('[data-pph]');if(!i)continue;const c=document.createElement('small');c.className='cd5';c.textContent=i.dataset.pph.replace(/^seat_/,'').slice(0,5);w.append(c)}};
new MutationObserver(put).observe(document.body,{childList:true,subtree:true});put();
document.addEventListener('click',(e)=>{if(e.target.closest('[data-add]')){e.stopPropagation();e.preventDefault();parent.postMessage('aib-add',location.origin)}},true);
for(const k of ['pointermove','pointerdown','keydown','wheel','touchmove'])addEventListener(k,()=>parent.postMessage('aib-busy',location.origin),{passive:true,capture:true});
})();
