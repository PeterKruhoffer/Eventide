"""Exercise the built server and its real session, CSRF and SQLite layers."""
import os
import re
import socket
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from http.cookiejar import CookieJar
from pathlib import Path
from threading import Barrier
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import HTTPCookieProcessor, build_opener

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / 'target/debug/eventide'
EVENT = '/event/harbour'


@contextmanager
def server(directory):
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        port = s.getsockname()[1]
    url = f'http://127.0.0.1:{port}'
    with subprocess.Popen([BIN], cwd=directory, env=dict(os.environ, SERVER_PORT=str(port))) as proc:
        try:
            for _ in range(100):
                try:
                    Browser(url).get('/up')
                    break
                except URLError:
                    time.sleep(.05)
            else:
                raise RuntimeError('Server did not start')
            yield url
        finally:
            proc.terminate()
            proc.wait(timeout=5)


class Browser:
    def __init__(self, url, key=None):
        self.url = url
        self.client = build_opener(HTTPCookieProcessor(CookieJar()))
        self.get('/')
        if key:
            assert 'Event desk' in self.post('/login', password=key)

    def get(self, path, status=200, data=None):
        try:
            response = self.client.open(self.url + path, data, timeout=5)
        except HTTPError as e:
            response = e
        with response:
            html = response.read().decode()
            self.status = response.status
        assert self.status in (status if isinstance(status, tuple) else (status,)), (path, self.status, status)
        if token := re.search('name="_token" value="([^"]+)"', html):
            self.token = token[1]
        return html

    def post(self, path, status=200, **fields):
        fields.setdefault('_token', self.token)
        return self.get(path, status, urlencode(fields).encode())

    def act(self, action, revision, status=200, **fields):
        return self.post('/staff', status, action=action, revision=revision, **fields)


def workflow(url, keys, outsider):
    manager, admin = [Browser(url, key) for key in keys]
    visitor, other = Browser(url), Browser(url, outsider)
    draft = dict(title='Harbour Night', venue='Pier 4', zone='Europe/Copenhagen',
                 starts='2027-04-05T18:00', ends='2027-04-05T20:00', seats=1, question='Job title')
    assert 'End must' in manager.act('save', 0, 422, **(draft | {'ends': '2027-04-05T17:00'}))
    manager.act('save', 0, 403, _token='invalid', **draft)
    manager.act('save', 0, **draft)
    visitor.get(EVENT, 404)
    visitor.post(EVENT, 404, revision=1)
    manager.act('submit', 1)
    visitor.get(EVENT, 404)
    visitor.post(EVENT, 404, revision=1)
    manager.act('approve', 1, 403)
    admin.act('reject', 1, 422, note=' ')
    admin.act('reject', 1, note='Correct the venue')
    assert 'Correct the venue' in manager.get('/staff')
    draft['venue'] = 'Pier 9'
    manager.act('save', 1, **draft)
    manager.act('submit', 2)
    admin.act('approve', 1, 409)
    admin.act('approve', 2)
    assert 'Pier 9' in visitor.get(EVENT)
    guest = dict(name='Lee', email='Lee@example.org', revision=2)
    visitor.post(EVENT, 422, **guest)
    assert 'Lee' not in manager.get('/staff')
    assert 'Pending review' in visitor.post(EVENT, **guest, answer='Curator')
    visitor.post(EVENT, **(guest | {'email': 'lee@example.org'}), answer='Replacement')
    visitor.post(EVENT, name='Bo', email='bo@example.org', revision=2, answer='Designer')
    roster = manager.get('/staff')
    assert '0 of 1 seats filled' in roster and roster.count('lee@example.org') == 1
    assert 'Curator' in roster and 'Replacement' not in roster
    for page in [visitor.get('/staff'), visitor.act('accept', 2, guest=1), visitor.get(EVENT),
                 other.get('/staff?team=harbour'), other.act('save', 2, 409, team='harbour', **draft),
                 other.act('accept', 2, 409, team='harbour', guest=1)]:
        assert all(private not in page for private in ['Curator', 'lee@example.org', 'Correct the venue'])
    assert 'Harbour Night' not in other.get('/staff')
    draft.update(seats=2, question='Favourite colour', title='Harbour Morning', automatic=1)
    manager.act('save', 2, **draft)
    assert 'Pending review' in visitor.post(EVENT, name='Lou', email='lou@example.org', revision=2, answer='Chef')
    assert '0 of 1 seats filled' in manager.get('/staff')
    barrier = Barrier(2)

    def accept(client, guest_id):
        barrier.wait(timeout=5)
        page = client.act('accept', 2, (200, 409), guest=guest_id)
        assert '1 of 1 seats filled' in page and 'No seats left' in page
        return client.status

    with ThreadPoolExecutor(2) as pool:
        assert sorted(pool.map(accept, [manager, admin], [1, 2])) == [200, 409]
    for step in ['draft', 'submit', 'reject']:
        if step == 'submit':
            manager.act('submit', 3)
        if step == 'reject':
            admin.act('reject', 3, note='Check time')
        page = visitor.get(EVENT)
        assert 'Job title' in page and '1 seat · Manual review' in page and 'Morning' not in page and 'colour' not in page
        assert 'Pending review' in visitor.post(EVENT, name=step, email=f'{step}@example.org', revision=2, answer='Artist')
        assert 'No seats left' in admin.act('accept', 2, 409, guest=3)
    manager.act('save', 3, **draft)
    manager.act('submit', 4)
    admin.act('approve', 4)
    visitor.post(EVENT, 422, name='Pat', email='pat@example.org', revision=2, answer='Old')
    assert '2 seats · Automatic acceptance' in visitor.get(EVENT)
    assert 'Already applied' in visitor.post(EVENT, name='Lou', email='LOU@example.org', revision=4, answer='Replacement')
    assert '1 of 2 seats filled' in manager.get('/staff')
    barrier = Barrier(3)

    def book(name):
        client = Browser(url)
        barrier.wait(timeout=5)
        return client.post(EVENT, name=name, email=f'{name}@example.org', revision=4, answer='Azure')

    with ThreadPoolExecutor(3) as pool:
        pages = list(pool.map(book, ['Pat', 'PAT', 'Jo']))
    for outcome in ['Seat confirmed', 'Already applied', 'The event is full']:
        assert sum(outcome in page for page in pages) == 1
    roster = manager.get('/staff')
    assert roster.count('pat@example.org') == 1 and 'Replacement' not in roster
    assert '2 of 2 seats filled' in roster
    manager.post('/logout')
    assert 'Curator' not in manager.get('/staff')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as directory:
        def team(name):
            output = subprocess.check_output([BIN, 'team:create', name], cwd=directory, text=True)
            return [line.split(': ')[1] for line in output.splitlines()]

        Path(directory, '.env.example').write_bytes((ROOT / '.env.example').read_bytes())
        subprocess.run([BIN, 'key:generate'], cwd=directory, check=True)
        keys = team('harbour')
        outsider = team('elsewhere')[0]
        with server(directory) as url:
            workflow(url, keys, outsider)
        with server(directory) as url:
            page = Browser(url).get(EVENT)
            assert 'Version 2' in page and '2 seats' in page and 'Favourite colour' in page
            roster = Browser(url, keys[1]).get('/staff')
            for text in ['2 of 2 seats filled', 'Correct the venue', 'Check time', 'V2 · Approved',
                         'Job title: <strong>Chef', 'Favourite colour: <strong>Azure', 'Curator', 'Designer']:
                assert text in roster, text
            assert roster.count('>Accepted<') == 2 and roster.count('>Pending<') == 6
    print('Booking workflow passed, including concurrent acceptance and restart.')
