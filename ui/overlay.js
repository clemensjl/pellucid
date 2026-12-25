import { call } from './ipc.js';
document.body.addEventListener('click', () => call('overlay.hide'));
call('overlay.ready');
