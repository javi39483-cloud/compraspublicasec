/**
 * Provincias y cantones del Ecuador (dataset completo para selects).
 *
 * Generado el 2026-12-15 raspando la tabla «Cantones y cabeceras
 * cantonales de Ecuador» de Wikipedia:
 * https://es.wikipedia.org/wiki/Anexo:Cantones_de_Ecuador
 * (curl del HTML + parseo de la tabla #mwIA: columnas Cantón/Provincia;
 * se quita el prefijo «Cantón » de cada nombre). Resultado: 24 provincias
 * y 223 cantones (incluye los de creación reciente que trae la tabla,
 * p. ej. Borbón 2026). Orden: el de la tabla en ambos niveles.
 *
 * Los valores de la API SERCOP suelen venir en mayúsculas; el filtro
 * cliente compara sin distinguir caso (ver `filtrarInfimas`).
 *
 * Excepción al scrape: el cantón de Pichincha se lista como «Quito» (así
 * lo trae la API en `locality`) en vez del formal «Distrito Metropolitano
 * de Quito» de la tabla, para que el filtro por cantón coincida.
 */
export const PROVINCIAS_EC: readonly {
  provincia: string;
  cantones: readonly string[];
}[] = [
  {
    provincia: "Esmeraldas",
    cantones: [
      "San Lorenzo",
      "Eloy Alfaro",
      "Rioverde",
      "Esmeraldas",
      "Muisne",
      "Atacames",
      "Quinindé",
      "Borbón",
    ],
  },
  {
    provincia: "Carchi",
    cantones: [
      "Tulcán",
      "Mira",
      "Espejo",
      "Montúfar",
      "San Pedro de Huaca",
      "Bolívar",
    ],
  },
  {
    provincia: "Imbabura",
    cantones: [
      "Ibarra",
      "San Miguel de Urcuquí",
      "Cotacachi",
      "Antonio Ante",
      "Otavalo",
      "Pimampiro",
    ],
  },
  {
    provincia: "Sucumbíos",
    cantones: [
      "Sucumbíos",
      "Gonzalo Pizarro",
      "Cascales",
      "Lago Agrio",
      "Putumayo",
      "Cuyabeno",
      "Shushufindi",
    ],
  },
  {
    provincia: "Manabí",
    cantones: [
      "Pedernales",
      "Chone",
      "Flavio Alfaro",
      "El Carmen",
      "Jama",
      "San Vicente",
      "Sucre",
      "Tosagua",
      "Rocafuerte",
      "Junín",
      "Bolívar",
      "Pichincha",
      "Portoviejo",
      "Jaramijó",
      "Manta",
      "Montecristi",
      "Santa Ana",
      "Jipijapa",
      "Veinticuatro de Mayo",
      "Olmedo",
      "Puerto López",
      "Paján",
    ],
  },
  {
    provincia: "Santo Domingo de los Tsáchilas",
    cantones: [
      "La Concordia",
      "Santo Domingo",
    ],
  },
  {
    provincia: "Pichincha",
    cantones: [
      "Puerto Quito",
      "Pedro Vicente Maldonado",
      "San Miguel de Los Bancos",
      "Quito",
      "Pedro Moncayo",
      "Cayambe",
      "Rumiñahui",
      "Mejía",
    ],
  },
  {
    provincia: "Napo",
    cantones: [
      "El Chaco",
      "Quijos",
      "Archidona",
      "Tena",
      "Carlos Julio Arosemena Tola",
    ],
  },
  {
    provincia: "Orellana",
    cantones: [
      "Loreto",
      "Francisco de Orellana",
      "La Joya de los Sachas",
      "Aguarico",
    ],
  },
  {
    provincia: "Pastaza",
    cantones: [
      "Mera",
      "Santa Clara",
      "Arajuno",
      "Pastaza",
    ],
  },
  {
    provincia: "Los Ríos",
    cantones: [
      "Buena Fe",
      "Valencia",
      "Quevedo",
      "Quinsaloma",
      "Palenque",
      "Mocache",
      "Ventanas",
      "Vinces",
      "Baba",
      "Puebloviejo",
      "Urdaneta",
      "Babahoyo",
      "Montalvo",
    ],
  },
  {
    provincia: "Cotopaxi",
    cantones: [
      "Sigchos",
      "La Maná",
      "Latacunga",
      "Saquisilí",
      "Pujilí",
      "Pangua",
      "Salcedo",
    ],
  },
  {
    provincia: "Bolívar",
    cantones: [
      "Guaranda",
      "Las Naves",
      "Echeandía",
      "Caluma",
      "Chimbo",
      "San Miguel",
      "Chillanes",
    ],
  },
  {
    provincia: "Tungurahua",
    cantones: [
      "Ambato",
      "Santiago de Píllaro",
      "Patate",
      "Baños de Agua Santa",
      "San Pedro de Pelileo",
      "Cevallos",
      "Tisaleo",
      "Mocha",
      "Quero",
    ],
  },
  {
    provincia: "Chimborazo",
    cantones: [
      "Guano",
      "Penipe",
      "Riobamba",
      "Colta",
      "Chambo",
      "Pallatanga",
      "Guamote",
      "Alausí",
      "Cumandá",
      "Chunchi",
    ],
  },
  {
    provincia: "Morona Santiago",
    cantones: [
      "Palora",
      "Pablo Sexto",
      "Huamboya",
      "Morona",
      "Taisha",
      "Sucúa",
      "Santiago",
      "Logroño",
      "Tiwintza",
      "Limón Indanza",
      "San Juan Bosco",
      "Gualaquiza",
      "Sevilla Don Bosco",
    ],
  },
  {
    provincia: "Guayas",
    cantones: [
      "El Empalme",
      "Balzar",
      "Colimes",
      "Palestina",
      "Santa Lucía",
      "Pedro Carbo",
      "Isidro Ayora",
      "Lomas de Sargentillo",
      "Nobol",
      "Daule",
      "Salitre",
      "Samborondón",
      "San Jacinto de Yaguachi",
      "Alfredo Baquerizo Moreno",
      "Milagro",
      "Simón Bolívar",
      "Naranjito",
      "General Antonio Elizalde",
      "Coronel Marcelino Maridueña",
      "El Triunfo",
      "Durán",
      "Guayaquil",
      "Playas",
      "Naranjal",
      "Balao",
    ],
  },
  {
    provincia: "Santa Elena",
    cantones: [
      "Santa Elena",
      "La Libertad",
      "Salinas",
    ],
  },
  {
    provincia: "Cañar",
    cantones: [
      "La Troncal",
      "Cañar",
      "Suscal",
      "El Tambo",
      "Azogues",
      "Biblián",
      "Déleg",
    ],
  },
  {
    provincia: "Azuay",
    cantones: [
      "Sevilla de Oro",
      "Paute",
      "Guachapala",
      "El Pan",
      "Gualaceo",
      "Chordeleg",
      "Sígsig",
      "Cuenca",
      "Santa Isabel",
      "Pucará",
      "Camilo Ponce Enríquez",
      "San Fernando",
      "Girón",
      "Nabón",
      "Oña",
    ],
  },
  {
    provincia: "El Oro",
    cantones: [
      "El Guabo",
      "Machala",
      "Pasaje",
      "Chilla",
      "Zaruma",
      "Santa Rosa",
      "Atahualpa",
      "Arenillas",
      "Huaquillas",
      "Las Lajas",
      "Marcabelí",
      "Balsas",
      "Piñas",
      "Portovelo",
    ],
  },
  {
    provincia: "Loja",
    cantones: [
      "Saraguro",
      "Loja",
      "Chaguarpamba",
      "Olmedo",
      "Catamayo",
      "Paltas",
      "Puyango",
      "Pindal",
      "Celica",
      "Zapotillo",
      "Macará",
      "Sozoranga",
      "Calvas",
      "Gonzanamá",
      "Quilanga",
      "Espíndola",
    ],
  },
  {
    provincia: "Zamora Chinchipe",
    cantones: [
      "Yacuambi",
      "Yantzaza",
      "El Pangui",
      "Zamora",
      "Centinela del Cóndor",
      "Paquisha",
      "Nangaritza",
      "Palanda",
      "Chinchipe",
    ],
  },
  {
    provincia: "Galápagos",
    cantones: [
      "Isabela",
      "San Cristóbal",
      "Santa Cruz",
    ],
  },
];

/** Cantones (lista completa) de una provincia del dataset; `[]` si no existe. */
export function cantonesDeProvincia(provincia: string): readonly string[] {
  return (
    PROVINCIAS_EC.find((p) => p.provincia === provincia)?.cantones ?? []
  );
}
