# Petit serveur web local pour AI Kart.
# Les navigateurs refusent de charger les modules JavaScript du jeu (src/*.js) depuis un fichier
# ouvert directement (file://) : il faut une adresse http://. Ce script sert le dossier du jeu
# sur http://localhost (accessible uniquement depuis cet ordinateur) et ouvre le navigateur.
# Fermer la fenêtre arrête le serveur.

import functools
import http.server
import os
import socket
import sys
import webbrowser

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class GameHandler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header('Cache-Control', 'no-store')  # always the latest version of the files
        super().end_headers()

    def log_message(self, *args):
        pass  # keep the window quiet


def free_port():
    for port in range(8080, 8100):
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
            try:
                probe.bind(('127.0.0.1', port))
                return port
            except OSError:
                continue
    return None


def main():
    port = free_port()
    if port is None:
        print("Aucun port libre entre 8080 et 8099 : impossible de lancer le jeu.")
        sys.exit(1)
    handler = functools.partial(GameHandler, directory=ROOT)
    server = http.server.ThreadingHTTPServer(('127.0.0.1', port), handler)
    url = f'http://localhost:{port}/'
    print()
    print(f'  AI Kart est lancé sur {url}')
    print('  (une connexion Internet est nécessaire pour la bibliothèque 3D et les polices)')
    print()
    print('  Laissez cette fenêtre ouverte pendant que vous jouez.')
    print('  Fermez-la pour arrêter le jeu.')
    print()
    webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == '__main__':
    main()
