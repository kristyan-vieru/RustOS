#!/bin/bash
TARGET='$6$o5t3UeDuMRD39ygw$hh4Q324YNOUNLYstkrejL6nlSusjVaa4jlJ7KbWKUU7bGLVKRqguLOmyNj0O/9tRRmofy4ya1Pqrlj9bcsyZe.'
SALT='o5t3UeDuMRD39ygw'
for c in vboxuser password ubuntu 123456 1234 changeme letmein admin rustos builder user virtualbox oracle qwerty linux test demo rust os vbox guest pass 12345 12345678 root secret mypassword password123 ubuntu123; do
  got=$(openssl passwd -6 -salt "$SALT" "$c" 2>/dev/null)
  if [ "$got" = "$TARGET" ]; then echo "MATCH:$c"; exit 0; fi
done
echo "no match in list"
