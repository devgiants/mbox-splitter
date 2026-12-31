# Architecture du CLI séquentiel

Le binaire Rust traite les arguments, valide le fichier ouvert et parcourt les octets avec un lecteur tamponné. La recherche saute jusqu’au prochain LF puis compare les cinq octets du séparateur sans accumuler la ligne. Les positions et compteurs utilisent des entiers sur 64 bits.

Le découpage conserve les positions du groupe courant et du message en cours. Quand un message entier ferait dépasser la limite, le CLI relit la plage du groupe précédent depuis le même fichier, la copie puis reprend le parcours à la position sauvegardée. Ce choix demande une source stable et deux lectures des données pour borner la mémoire indépendamment des volumes.

Chaque sortie transite par un fichier exclusif .partial dans la destination, avec des droits limités au propriétaire sous Unix. Après copie complète et synchronisation, un lien physique publie le nom définitif sans remplacement. Le nom temporaire est ensuite retiré. La destination doit être de confiance et stable pendant le traitement. Sous Linux, le descripteur du répertoire maintenu ouvert via /proc/self/fd limite les risques de redirection du chemin. La dépendance libc fournit les drapeaux Unix d’ouverture, notamment pour éviter le blocage sur une FIFO. Aucun runtime asynchrone n’est nécessaire.
