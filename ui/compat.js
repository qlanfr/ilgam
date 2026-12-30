'use strict';
// 옛 맥의 웹 화면에 없는 기능을 채운다. 새 맥과 윈도우에서는 아무 일도 하지 않는다.
// macOS 10.15에는 replaceChildren이 없다(Safari 14부터).
if (!Element.prototype.replaceChildren) {
  Element.prototype.replaceChildren = function (...kids) { this.textContent = ''; this.append(...kids); };
}
// macOS 12.2까지는 대화상자(dialog)가 없다(Safari 15.4부터). 가운데에 띄우고 닫는 것만 흉내 낸다. 모양은 styles.css의 .dialog-old에 있다.
for (const d of document.querySelectorAll('dialog')) {
  if (d.showModal) continue;
  d.classList.add('dialog-old');
  d.showModal = () => { d.setAttribute('open', ''); document.body.classList.add('dialog-on'); };
  d.close = () => {
    if (!d.hasAttribute('open')) return;
    d.removeAttribute('open'); document.body.classList.remove('dialog-on');
    d.dispatchEvent(new Event('close'));
  };
}
