// Klick auf das Symbol in der Leiste. Erweiterungen dürfen ihr Popup zur Laufzeit tauschen, darum fragen wir jedes Mal.
(async () => {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  const popup = await chrome.action.getPopup(tab ? { tabId: tab.id } : {});
  if (popup) return location.replace(popup);
  const worker = await navigator.serviceWorker.ready;
  worker.active.postMessage({ pellucid: 'click' });
  setTimeout(close, 50);
})();
