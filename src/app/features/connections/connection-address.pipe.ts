import { Pipe, PipeTransform } from '@angular/core';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';

/** `{{ connection | connectionAddress }}` → "localhost:5432 / shop", without the database when it has none; a file's path alone. */
@Pipe({ name: 'connectionAddress' })
export class ConnectionAddressPipe implements PipeTransform {
  transform(connection: ConnectionConfig): string {
    if (ENGINE_TRAITS[connection.engine].fileBased) {
      return connection.database ?? '';
    }
    const address = `${connection.host}:${connection.port}`;
    return connection.database ? `${address} / ${connection.database}` : address;
  }
}
